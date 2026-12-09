use std::str::FromStr;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use optiondesk_ai_providers::{AiRuntimeSettings, MarketContextPayload};
use optiondesk_core::{DataState, Timeframe};
use optiondesk_indicators::compute_snapshot;
use optiondesk_skill_engine::PipelineOutput;
use serde::Deserialize;
use serde_json::json;
use tracing::warn;

use crate::risk::{self, RiskRequest};
use crate::state::AppState;
use crate::strategies::{classify_regime, evaluate_strategies, to_signal_states};

fn bar_minutes(tf: Timeframe) -> u32 {
    match tf {
        Timeframe::M1 => 1,
        Timeframe::M5 => 5,
        Timeframe::M15 => 15,
        Timeframe::M30 => 30,
        Timeframe::H1 => 60,
        Timeframe::D1 => 390,
    }
}

fn quote_age_secs(snap: &optiondesk_market_data::MarketSnapshot) -> Option<i64> {
    snap.quote
        .exchange_timestamp
        .or(Some(snap.provenance.retrieved_at))
        .map(|t| (Utc::now() - t).num_seconds())
}

fn ensure_research(state: &AppState) -> Option<PipelineOutput> {
    let symbol = state.symbol.read().clone();
    let tf = *state.timeframe.read();
    let snap = state.cache.get(&symbol, tf)?;
    // Chart TF does not redefine canonical strategy TF; scan uses polled bars.
    let out = state.research.evaluate(
        &symbol,
        &snap.candles.candles,
        bar_minutes(tf).max(5),
        snap.provenance.state,
        snap.status.session,
        quote_age_secs(&snap),
    );
    Some(out)
}

#[derive(Debug, Deserialize)]
pub struct CandleQuery {
    pub symbol: Option<String>,
    pub timeframe: Option<String>,
    #[allow(dead_code)]
    pub range: Option<String>,
}

pub async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    let last = state.cache.last_successful_update();
    let err = state.cache.last_error();
    Json(json!({
        "ok": true,
        "service": "optiondesk-ai",
        "market_provider": state.config.market_data.provider,
        "last_successful_update": last,
        "last_error": err,
        "live_execution_enabled": state.config.trading.live_execution_enabled,
    }))
}

pub async fn market_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    let tf = *state.timeframe.read();
    if let Some(snap) = state.cache.get(&symbol, tf) {
        return Json(serde_json::to_value(snap.status).unwrap_or(json!({})));
    }
    Json(json!({
        "symbol": symbol,
        "session": "UNKNOWN",
        "is_open": false,
        "notes": ["No cached snapshot yet"]
    }))
}

pub async fn market_snapshot(
    State(state): State<AppState>,
    Query(q): Query<CandleQuery>,
) -> Json<serde_json::Value> {
    let symbol = q
        .symbol
        .unwrap_or_else(|| state.symbol.read().clone())
        .to_ascii_uppercase();
    let tf = q
        .timeframe
        .as_deref()
        .and_then(|s| Timeframe::from_str(s).ok())
        .unwrap_or_else(|| *state.timeframe.read());

    if let Some(tf_str) = q.timeframe.as_deref() {
        if let Ok(parsed) = Timeframe::from_str(tf_str) {
            *state.timeframe.write() = parsed;
            state.poller.set_timeframe(parsed);
        }
    }

    if let Some(snap) = state.cache.get(&symbol, tf) {
        let ind = compute_snapshot(&snap.candles.candles);
        let regime = classify_regime(&ind, &snap.candles.candles);
        let strategies = evaluate_strategies(&snap.candles.candles, &ind, snap.provenance.state);
        return Json(json!({
            "symbol": snap.symbol,
            "timeframe": snap.timeframe,
            "quote": snap.quote,
            "candles": snap.candles.candles,
            "status": snap.status,
            "provenance": snap.provenance,
            "previous_session_high": snap.previous_session_high,
            "previous_session_low": snap.previous_session_low,
            "live_allowed": false,
            "reason": snap.reason,
            "last_successful_update": snap.last_successful_update,
            "indicators": ind,
            "regime": regime,
            "strategies": strategies,
            "signals": to_signal_states(&strategies),
        }));
    }

    // Attempt one refresh if cache empty
    match state.poller.refresh_once().await {
        Ok(snap) => {
            let ind = compute_snapshot(&snap.candles.candles);
            let regime = classify_regime(&ind, &snap.candles.candles);
            let strategies =
                evaluate_strategies(&snap.candles.candles, &ind, snap.provenance.state);
            Json(json!({
                "symbol": snap.symbol,
                "timeframe": snap.timeframe,
                "quote": snap.quote,
                "candles": snap.candles.candles,
                "status": snap.status,
                "provenance": snap.provenance,
                "previous_session_high": snap.previous_session_high,
                "previous_session_low": snap.previous_session_low,
                "live_allowed": false,
                "reason": snap.reason,
                "last_successful_update": snap.last_successful_update,
                "indicators": ind,
                "regime": regime,
                "strategies": strategies,
                "signals": to_signal_states(&strategies),
            }))
        }
        Err(e) => Json(json!({
            "symbol": symbol,
            "timeframe": tf.as_str(),
            "candles": [],
            "live_allowed": false,
            "reason": "Market data unavailable",
            "provenance": {
                "state": "UNAVAILABLE",
                "source": state.config.market_data.provider,
                "retrieved_at": Utc::now(),
                "warnings": [e.to_string()],
                "provider_health": "UNREACHABLE"
            },
            "error": e.to_string(),
        })),
    }
}

pub async fn market_candles(
    State(state): State<AppState>,
    Query(q): Query<CandleQuery>,
) -> Json<serde_json::Value> {
    let snap = market_snapshot(State(state), Query(q)).await;
    let v = snap.0;
    Json(json!({
        "symbol": v.get("symbol"),
        "timeframe": v.get("timeframe"),
        "candles": v.get("candles"),
        "provenance": v.get("provenance"),
        "error": v.get("error"),
    }))
}

pub async fn indicators(State(state): State<AppState>) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    let tf = *state.timeframe.read();
    if let Some(snap) = state.cache.get(&symbol, tf) {
        let ind = compute_snapshot(&snap.candles.candles);
        return Json(serde_json::to_value(ind).unwrap_or(json!({})));
    }
    Json(json!({"error": "no cached market data"}))
}

pub async fn strategies_handler(State(state): State<AppState>) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    let tf = *state.timeframe.read();
    if let Some(snap) = state.cache.get(&symbol, tf) {
        let ind = compute_snapshot(&snap.candles.candles);
        let strategies = evaluate_strategies(&snap.candles.candles, &ind, snap.provenance.state);
        return Json(json!({
            "regime": classify_regime(&ind, &snap.candles.candles),
            "strategies": strategies,
            "signals": to_signal_states(&strategies),
            "live_recommendation": false,
            "note": "Research setups only. Live options recommendations blocked without verified quotes."
        }));
    }
    Json(json!({"strategies": [], "error": "no cached market data"}))
}

pub async fn signals_current(State(state): State<AppState>) -> Json<serde_json::Value> {
    if let Some(out) = ensure_research(&state) {
        return Json(json!({
            "signals": out.scan.hits,
            "entry": out.entry,
            "decision": out.decision.directional_state,
            "live_recommendation": false,
            "note": "Persistent research signals from skill-engine"
        }));
    }
    Json(json!({"signals": [], "error": "no cached market data"}))
}

pub async fn signals_history(State(state): State<AppState>) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    match state.research.store.list_history(&symbol, 100) {
        Ok(rows) => Json(json!({"symbol": symbol, "signals": rows})),
        Err(e) => Json(json!({"error": e.to_string()})),
    }
}

pub async fn signals_by_id(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    match state.research.store.get_signal(&id) {
        Ok(Some(row)) => Json(serde_json::to_value(row).unwrap_or(json!({}))),
        Ok(None) => Json(json!({"error": "not found", "signal_id": id})),
        Err(e) => Json(json!({"error": e.to_string()})),
    }
}

pub async fn skills_list(State(state): State<AppState>) -> Json<serde_json::Value> {
    let skills: Vec<_> = state
        .research
        .registry
        .list()
        .into_iter()
        .map(|s| {
            json!({
                "name": s.name,
                "version": s.version,
                "description": s.description,
                "dependencies": s.dependencies,
                "output_schema": s.output_schema,
                "permitted_tools": s.permitted_tools,
            })
        })
        .collect();
    Json(json!({"skills": skills, "count": skills.len()}))
}

pub async fn skills_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let out = ensure_research(&state);
    Json(json!({
        "skills_loaded": state.research.registry.len(),
        "pipeline": {
            "market_data": out.is_some(),
            "scanner": out.as_ref().map(|o| !o.scan.hits.is_empty()),
            "entry": out.as_ref().map(|o| format!("{:?}", o.entry.state)),
            "exit_plan": out.as_ref().map(|o| !o.plans.is_empty()),
            "risk": out.as_ref().map(|o| o.eligibility.live_options_ok),
        },
        "note": "Statuses derived from last deterministic pipeline evaluation"
    }))
}

pub async fn scanner_results(State(state): State<AppState>) -> Json<serde_json::Value> {
    match ensure_research(&state) {
        Some(out) => Json(serde_json::to_value(out.scan).unwrap_or(json!({}))),
        None => Json(json!({"hits": [], "error": "no cached market data"})),
    }
}

pub async fn market_regime(State(state): State<AppState>) -> Json<serde_json::Value> {
    match ensure_research(&state) {
        Some(out) => Json(serde_json::to_value(out.regime).unwrap_or(json!({}))),
        None => Json(json!({"regime": "INSUFFICIENT_DATA"})),
    }
}

pub async fn market_mtf(State(state): State<AppState>) -> Json<serde_json::Value> {
    match ensure_research(&state) {
        Some(out) => Json(serde_json::to_value(out.mtf).unwrap_or(json!({}))),
        None => Json(json!({"insufficient": true})),
    }
}

pub async fn trade_plans(State(state): State<AppState>) -> Json<serde_json::Value> {
    match ensure_research(&state) {
        Some(out) => Json(json!({"plans": out.plans})),
        None => Json(json!({"plans": []})),
    }
}

pub async fn decision_current(State(state): State<AppState>) -> Json<serde_json::Value> {
    match ensure_research(&state) {
        Some(out) => Json(serde_json::to_value(out.decision).unwrap_or(json!({}))),
        None => Json(json!({
            "symbol": state.symbol.read().clone(),
            "directional_state": "BLOCKED",
            "live_options_eligibility": "BLOCKED",
            "market_regime": "INSUFFICIENT_DATA",
            "selected_signal_id": null,
            "supporting_evidence": [],
            "contradicting_evidence": [],
            "missing_requirements": ["market_snapshot"],
            "risk_reasons": ["no cached market data"],
            "evaluated_at": null,
            "data_timestamp": null
        })),
    }
}

pub async fn risk_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    match ensure_research(&state) {
        Some(out) => Json(serde_json::to_value(out.eligibility).unwrap_or(json!({}))),
        None => Json(json!({
            "pass_research": false,
            "live_options_ok": false,
            "reasons": ["no cached market data"]
        })),
    }
}

pub async fn options_chain() -> Json<serde_json::Value> {
    Json(json!({
        "available": false,
        "reason": "No API-key-free reliable options chain provider configured",
        "contracts": [],
        "live_recommendation": false
    }))
}

pub async fn ai_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let settings = state.ai_settings.get();
    match state.ai.provider().connection_status().await {
        Ok(mut status) => {
            status.active_model = settings.model.clone();
            status.embedding_model = settings.embedding_model.clone();
            Json(serde_json::to_value(status).unwrap_or(json!({})))
        }
        Err(e) => Json(json!({
            "provider": settings.provider,
            "connected": false,
            "message": e.to_string(),
            "active_model": settings.model,
        })),
    }
}

pub async fn ai_settings_get(State(state): State<AppState>) -> Json<AiRuntimeSettings> {
    Json(state.ai_settings.get())
}

pub async fn ai_settings_put(
    State(state): State<AppState>,
    Json(body): Json<AiRuntimeSettings>,
) -> Json<AiRuntimeSettings> {
    let updated = state.ai_settings.update(|s| *s = body);
    Json(updated)
}

pub async fn ai_test_connection(State(state): State<AppState>) -> Json<serde_json::Value> {
    match state.ai.provider().connection_status().await {
        Ok(s) => Json(serde_json::to_value(s).unwrap_or(json!({}))),
        Err(e) => Json(json!({"connected": false, "message": e.to_string()})),
    }
}

pub async fn ai_test_inference(State(state): State<AppState>) -> Json<serde_json::Value> {
    let cfg = state.ai_settings.get();
    let ctx = MarketContextPayload {
        symbol: "SPY".into(),
        timeframe: "test".into(),
        price: None,
        change_percent: None,
        data_state: "UNAVAILABLE".into(),
        market_session: "UNKNOWN".into(),
        ema9: None,
        ema21: None,
        rsi14: None,
        vwap: None,
        regime: None,
        signals: vec![],
        news_headlines: vec![],
        provenance_warnings: vec!["Connection test — no market payload".into()],
        data_timestamp: None,
    };
    match state
        .ai
        .provider()
        .analyze_agent(
            "technical",
            &cfg.model,
            &ctx,
            cfg.temperature,
            cfg.timeout_seconds.min(45),
        )
        .await
    {
        Ok((analysis, latency_ms)) => Json(json!({
            "ok": true,
            "model": cfg.model,
            "latency_ms": latency_ms,
            "analysis": analysis,
            "decision": "BLOCKED"
        })),
        Err(e) => Json(json!({
            "ok": false,
            "model": cfg.model,
            "error": e.to_string(),
            "decision": "BLOCKED"
        })),
    }
}

pub async fn ai_analyze(State(state): State<AppState>) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    let tf = *state.timeframe.read();
    let Some(snap) = state.cache.get(&symbol, tf) else {
        return Json(json!({
            "ok": false,
            "error": "No validated market snapshot available",
            "decision": "BLOCKED"
        }));
    };
    if matches!(snap.provenance.state, DataState::Unavailable) {
        return Json(json!({
            "ok": false,
            "error": "Market data UNAVAILABLE — refusing AI analysis on empty data",
            "decision": "BLOCKED"
        }));
    }
    let ind = compute_snapshot(&snap.candles.candles);
    let research = ensure_research(&state);
    let decision = research.as_ref().map(|o| &o.decision);
    let skill_hint = state
        .research
        .registry
        .ollama_instructions("supervisor")
        .unwrap_or_default();
    let ctx = MarketContextPayload {
        symbol: snap.symbol.clone(),
        timeframe: snap.timeframe.clone(),
        price: snap.quote.price,
        change_percent: snap.quote.change_percent,
        data_state: snap.provenance.state.as_str().into(),
        market_session: format!("{:?}", snap.status.session),
        ema9: ind.ema9,
        ema21: ind.ema21,
        rsi14: ind.rsi14,
        vwap: ind.vwap,
        regime: decision.map(|d| format!("{:?}", d.market_regime)),
        signals: research
            .as_ref()
            .map(|o| {
                o.scan
                    .hits
                    .iter()
                    .map(|h| format!("{} {:?}", h.strategy_id, h.direction))
                    .collect()
            })
            .unwrap_or_default(),
        news_headlines: vec![
            "Explain deterministic Rust results only. Do not invent entries or approve trades."
                .into(),
            skill_hint.chars().take(1200).collect(),
            decision
                .map(|d| {
                    format!(
                        "directional_state={:?} eligibility={} conflict={:?}",
                        d.directional_state, d.live_options_eligibility, d.conflict_explanation
                    )
                })
                .unwrap_or_default(),
        ],
        provenance_warnings: snap.provenance.warnings.clone(),
        data_timestamp: snap.provenance.exchange_timestamp,
    };
    // Deterministic decision is published regardless of Ollama availability
    let deterministic = json!({
        "decision": decision,
        "eligibility": research.as_ref().map(|o| &o.eligibility),
        "entry": research.as_ref().map(|o| &o.entry),
        "plans": research.as_ref().map(|o| &o.plans),
        "live_recommendation": false,
    });
    let bundle = state.ai.analyze(ctx).await;
    let mut out = serde_json::to_value(bundle).unwrap_or(json!({}));
    if let Some(obj) = out.as_object_mut() {
        obj.insert("deterministic".into(), deterministic);
        obj.insert(
            "note".into(),
            json!("Ollama explains Rust results; quantitative engine does not wait on AI"),
        );
    }
    Json(out)
}

pub async fn risk_check(Json(req): Json<RiskRequest>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(risk::evaluate(&req)).unwrap_or(json!({})))
}

pub async fn unimplemented_endpoint(path: &str) -> Json<serde_json::Value> {
    Json(json!({
        "implemented": false,
        "endpoint": path,
        "message": "Endpoint reserved — not implemented in this milestone"
    }))
}

pub async fn news() -> Json<serde_json::Value> {
    unimplemented_endpoint("/api/news").await
}

pub async fn positions() -> Json<serde_json::Value> {
    unimplemented_endpoint("/api/positions").await
}

pub async fn journal() -> Json<serde_json::Value> {
    unimplemented_endpoint("/api/journal").await
}

pub async fn ws_market(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.poller.subscribe();
    let state_send = state.clone();

    // Send current snapshot immediately if available
    let symbol = state.symbol.read().clone();
    let tf = *state.timeframe.read();
    if let Some(snap) = state.cache.get(&symbol, tf) {
        let ind = compute_snapshot(&snap.candles.candles);
        let payload = json!({
            "type": "market.snapshot",
            "payload": {
                "snapshot": snap,
                "indicators": ind,
            }
        });
        if sender
            .send(Message::Text(payload.to_string().into()))
            .await
            .is_err()
        {
            return;
        }
    }

    let send_task = tokio::spawn(async move {
        while let Ok(event) = rx.recv().await {
            let symbol = state_send.symbol.read().clone();
            let tf = *state_send.timeframe.read();
            if let Some(snap) = state_send.cache.get(&symbol, tf) {
                let out = state_send.research.evaluate(
                    &snap.symbol,
                    &snap.candles.candles,
                    bar_minutes(tf).max(5),
                    snap.provenance.state,
                    snap.status.session,
                    quote_age_secs(&snap),
                );
                for ev in state_send.research.drain_new_events(&out) {
                    if sender
                        .send(Message::Text(ev.to_string().into()))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
            let msg = match serde_json::to_string(&event) {
                Ok(s) => s,
                Err(_) => continue,
            };
            if sender.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        if let Message::Close(_) = msg {
            break;
        }
        if let Message::Text(t) = msg {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
                if v.get("type").and_then(|x| x.as_str()) == Some("set_timeframe") {
                    if let Some(tf) = v
                        .get("timeframe")
                        .and_then(|x| x.as_str())
                        .and_then(|s| Timeframe::from_str(s).ok())
                    {
                        *state.timeframe.write() = tf;
                        state.poller.set_timeframe(tf);
                        if let Err(e) = state.poller.refresh_once().await {
                            warn!(error = %e, "refresh after timeframe change failed");
                        }
                    }
                }
            }
        }
    }
    send_task.abort();
}
