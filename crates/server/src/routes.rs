use std::str::FromStr;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use optiondesk_ai_providers::{rsi_evidence, AiRuntimeSettings, MarketContextPayload};
use optiondesk_core::{DataState, Timeframe};
use optiondesk_indicators::compute_snapshot;
use optiondesk_market_data::{MarketEvent, MarketSnapshot};
use optiondesk_skill_engine::schemas::Direction;
use optiondesk_skill_engine::{PipelineOutput, CANONICAL_SETUP_MINUTES};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;
use tracing::warn;

use crate::risk::{self, RiskRequest};
use crate::state::AppState;

/// Read-only view of last research evaluation. GET handlers must not mutate signals.
fn research_snapshot(state: &AppState) -> Option<PipelineOutput> {
    state.research.snapshot()
}

fn canonical_decision_json(out: &PipelineOutput) -> Value {
    serde_json::to_value(&out.decision).unwrap_or(json!({}))
}

fn resolve_chart_timeframe(state: &AppState, q: &CandleQuery) -> Timeframe {
    q.timeframe
        .as_deref()
        .and_then(|s| Timeframe::from_str(s).ok())
        .unwrap_or_else(|| state.poller.chart_timeframe())
}

fn apply_chart_timeframe_preference(state: &AppState, tf: Timeframe) {
    *state.timeframe.write() = tf;
    state.poller.set_chart_timeframe(tf);
}

fn strategies_from_research(out: &PipelineOutput) -> Vec<Value> {
    out.scan
        .hits
        .iter()
        .map(|h| {
            json!({
                "id": h.signal_id,
                "strategy": h.strategy_id,
                "direction": h.direction,
                "trigger_timestamp": h.trigger_candle_time,
                "evidence": h.supporting_evidence.iter().map(|e| &e.text).collect::<Vec<_>>(),
                "contradictions": h.contradicting_evidence.iter().map(|e| &e.text).collect::<Vec<_>>(),
                "underlying_price": h.trigger_close,
                "invalidation": h.invalidation_condition,
                "setup_score": null,
                "data_quality": h.data_provenance,
                "note": "Canonical skill-engine scanner output (5m setup feed)",
                "lifecycle": h.lifecycle,
            })
        })
        .collect()
}

fn signals_from_research(out: &PipelineOutput) -> Vec<Value> {
    if out.scan.hits.is_empty() {
        return vec![json!({
            "id": "00000000-0000-0000-0000-000000000000",
            "state": "WAIT",
            "strategy": null,
            "direction": null,
            "explanation": "No research setups currently meet deterministic criteria",
            "live_recommendation": false,
            "data_quality": DataState::Delayed,
        })];
    }
    out.scan
        .hits
        .iter()
        .map(|h| {
            let state = match h.direction {
                Direction::Bullish => "WATCH_CALL",
                Direction::Bearish => "WATCH_PUT",
                Direction::Neutral => "WAIT",
            };
            json!({
                "id": h.signal_id,
                "state": state,
                "strategy": h.strategy_id,
                "direction": h.direction,
                "explanation": h.supporting_evidence.first().map(|e| &e.text).unwrap_or(&h.invalidation_condition),
                "live_recommendation": false,
                "data_quality": h.data_provenance,
            })
        })
        .collect()
}

fn pack_market_snapshot_json(snap: &MarketSnapshot, research: Option<&PipelineOutput>) -> Value {
    let ind = compute_snapshot(&snap.candles.candles);
    let regime = research
        .map(|o| serde_json::to_value(o.regime.regime).unwrap_or(json!("INSUFFICIENT_DATA")))
        .unwrap_or(json!("INSUFFICIENT_DATA"));
    let (strategies, signals, decision) = match research {
        Some(out) => (
            strategies_from_research(out),
            signals_from_research(out),
            Some(canonical_decision_json(out)),
        ),
        None => (vec![], vec![], None),
    };

    let mut body = json!({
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
        "signals": signals,
        "strategy_setup_bar_minutes": CANONICAL_SETUP_MINUTES,
        "strategy_timeframe": Timeframe::M5.as_str(),
        "chart_timeframe": snap.timeframe,
        "note": "Chart candles use requested TF; research/strategy always uses canonical 5m feed",
    });
    if let Some(decision) = decision {
        if let Some(obj) = body.as_object_mut() {
            obj.insert("decision".into(), decision);
        }
    }
    body
}

async fn cached_or_refresh_chart(
    state: &AppState,
    symbol: &str,
    tf: Timeframe,
) -> Result<MarketSnapshot, String> {
    if let Some(snap) = state.cache.get(symbol, tf) {
        return Ok(snap);
    }
    state
        .poller
        .refresh_chart(tf)
        .await
        .map_err(|e| e.to_string())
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
        "strategy_timeframe": Timeframe::M5.as_str(),
        "chart_timeframe": state.poller.chart_timeframe().as_str(),
    }))
}

pub async fn market_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    let tf = state.poller.chart_timeframe();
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
        .as_deref()
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| state.symbol.read().clone());
    let tf = resolve_chart_timeframe(&state, &q);
    if q.timeframe.is_some() {
        apply_chart_timeframe_preference(&state, tf);
    }

    let research = research_snapshot(&state);

    match cached_or_refresh_chart(&state, &symbol, tf).await {
        Ok(snap) => Json(pack_market_snapshot_json(&snap, research.as_ref())),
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
                "warnings": [e.clone()],
                "provider_health": "UNREACHABLE"
            },
            "decision": research.as_ref().map(canonical_decision_json),
            "error": e,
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
    let tf = state.poller.chart_timeframe();
    if let Some(snap) = state.cache.get(&symbol, tf) {
        let ind = compute_snapshot(&snap.candles.candles);
        return Json(serde_json::to_value(ind).unwrap_or(json!({})));
    }
    Json(json!({"error": "no cached market data"}))
}

pub async fn strategies_handler(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(json!({
            "regime": out.regime.regime,
            "strategies": strategies_from_research(&out),
            "signals": signals_from_research(&out),
            "setup_bar_minutes": out.setup_bar_minutes,
            "live_recommendation": false,
            "note": "Research setups from canonical skill-engine snapshot only"
        })),
        None => Json(json!({
            "strategies": [],
            "signals": [],
            "error": "no research snapshot yet",
            "live_recommendation": false,
        })),
    }
}

pub async fn signals_current(State(state): State<AppState>) -> Json<serde_json::Value> {
    if let Some(out) = research_snapshot(&state) {
        return Json(json!({
            "signals": out.scan.hits,
            "entry": out.entry,
            "decision": out.decision.directional_state,
            "live_recommendation": false,
            "note": "Persistent research signals from skill-engine snapshot"
        }));
    }
    Json(json!({"signals": [], "error": "no research snapshot yet"}))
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
    let out = research_snapshot(&state);
    Json(json!({
        "skills_loaded": state.research.registry.len(),
        "pipeline": {
            "market_data": out.is_some(),
            "scanner": out.as_ref().map(|o| !o.scan.hits.is_empty()),
            "entry": out.as_ref().map(|o| format!("{:?}", o.entry.state)),
            "exit_plan": out.as_ref().map(|o| !o.plans.is_empty()),
            "risk": out.as_ref().map(|o| o.eligibility.live_options_ok),
        },
        "setup_bar_minutes": out.as_ref().map(|o| o.setup_bar_minutes).unwrap_or(CANONICAL_SETUP_MINUTES),
        "persistence_degraded": state.research.persistence_status(),
        "note": "Statuses derived from last canonical research snapshot (read-only)"
    }))
}

pub async fn scanner_results(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(serde_json::to_value(out.scan).unwrap_or(json!({}))),
        None => Json(json!({"hits": [], "error": "no research snapshot yet"})),
    }
}

pub async fn market_regime(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(serde_json::to_value(out.regime).unwrap_or(json!({}))),
        None => Json(json!({"regime": "INSUFFICIENT_DATA"})),
    }
}

pub async fn market_mtf(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(serde_json::to_value(out.mtf).unwrap_or(json!({}))),
        None => Json(json!({"insufficient": true})),
    }
}

pub async fn trade_plans(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(json!({"plans": out.plans})),
        None => Json(json!({"plans": []})),
    }
}

pub async fn decision_current(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(canonical_decision_json(&out)),
        None => Json(json!({
            "symbol": state.symbol.read().clone(),
            "directional_state": "BLOCKED",
            "live_options_eligibility": "BLOCKED",
            "market_regime": "INSUFFICIENT_DATA",
            "selected_signal_id": null,
            "supporting_evidence": [],
            "contradicting_evidence": [],
            "missing_requirements": ["research_snapshot"],
            "risk_reasons": ["no canonical research snapshot yet"],
            "evaluated_at": null,
            "data_timestamp": null
        })),
    }
}

pub async fn risk_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    match research_snapshot(&state) {
        Some(out) => Json(serde_json::to_value(out.eligibility).unwrap_or(json!({}))),
        None => Json(json!({
            "pass_research": false,
            "live_options_ok": false,
            "reasons": ["no research snapshot yet"]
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
        numerical_evidence: vec![rsi_evidence(None, None)],
        contradicting_facts: vec![],
        missing_confirmation: vec![],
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
    let chart_tf = state.poller.chart_timeframe();
    let Some(snap) = state.cache.get(&symbol, chart_tf) else {
        return Json(json!({
            "ok": false,
            "error": "No validated chart market snapshot available",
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

    let research = research_snapshot(&state);
    let decision = research.as_ref().map(|o| &o.decision);
    let skill_hint = state
        .research
        .registry
        .ollama_instructions("supervisor")
        .unwrap_or_default();
    let ind = compute_snapshot(&snap.candles.candles);

    let deterministic = json!({
        "decision": decision,
        "eligibility": research.as_ref().map(|o| &o.eligibility),
        "entry": research.as_ref().map(|o| &o.entry),
        "plans": research.as_ref().map(|o| &o.plans),
        "scan_hits": research.as_ref().map(|o| &o.scan.hits),
        "setup_bar_minutes": research.as_ref().map(|o| o.setup_bar_minutes).unwrap_or(CANONICAL_SETUP_MINUTES),
        "live_recommendation": false,
    });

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
                .unwrap_or_else(|| "no research snapshot — explain chart indicators only".into()),
        ],
        provenance_warnings: snap.provenance.warnings.clone(),
        data_timestamp: snap.provenance.exchange_timestamp,
        numerical_evidence: vec![rsi_evidence(ind.rsi14, snap.provenance.exchange_timestamp)],
        contradicting_facts: decision
            .map(|d| {
                d.contradicting_evidence
                    .iter()
                    .map(|e| e.text.clone())
                    .collect()
            })
            .unwrap_or_default(),
        missing_confirmation: decision
            .map(|d| d.missing_requirements.clone())
            .unwrap_or_default(),
    };

    let bundle = state.ai.analyze(ctx).await;
    let mut out = serde_json::to_value(bundle).unwrap_or(json!({}));
    if let Some(obj) = out.as_object_mut() {
        obj.insert("deterministic".into(), deterministic);
        obj.insert(
            "note".into(),
            json!("Ollama explains Rust results; quantitative engine does not wait on AI"),
        );
        if decision.is_none() {
            obj.insert(
                "warning".into(),
                json!("Research snapshot missing — deterministic block may be partial"),
            );
        }
    }
    Json(out)
}

pub async fn risk_check(Json(req): Json<RiskRequest>) -> Json<serde_json::Value> {
    let hypo = risk::evaluate(&req);
    let mut reasons = hypo.reasons.clone();
    reasons.push(
        "Client-supplied options_quotes_available and market_session_open are NOT verified server-side market facts".into(),
    );

    Json(json!({
        "approved": false,
        "hypothetical_approved": hypo.approved,
        "reasons": reasons,
        "max_loss_premium": hypo.max_loss_premium,
        "side_note": hypo.side_note,
        "live_eligibility": "BLOCKED",
        "server_authoritative": false,
        "client_supplied_flags": {
            "options_quotes_available": req.options_quotes_available,
            "market_session_open": req.market_session_open,
        },
        "note": "Hypothetical sizing only; live recommendations require server-verified eligibility",
    }))
}

pub async fn unimplemented_endpoint(path: &str) -> Json<serde_json::Value> {
    Json(json!({
        "implemented": false,
        "endpoint": path,
        "message": "Endpoint reserved — not implemented in this milestone"
    }))
}

pub async fn news(
    State(state): State<AppState>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Json<serde_json::Value> {
    let min: f64 = q
        .get("min_score")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.15);
    let limit: usize = q
        .get("limit")
        .and_then(|s| s.parse().ok())
        .unwrap_or(50)
        .min(200);
    match state.news.store().list_news(limit, min) {
        Ok(items) => Json(json!({
            "items": items,
            "count": items.len(),
            "min_score": min,
            "note": "Actual retrieved headlines only — empty means none stored yet"
        })),
        Err(e) => Json(json!({"items": [], "error": e.to_string()})),
    }
}

pub async fn news_by_id(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    match state.news.store().get_news(&id) {
        Ok(Some(item)) => Json(serde_json::to_value(item).unwrap_or(json!({}))),
        Ok(None) => Json(json!({"error": "not found", "news_id": id})),
        Err(e) => Json(json!({"error": e.to_string()})),
    }
}

pub async fn news_status(State(_state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "providers": ["fed_monetary", "fed_all", "yahoo_spy"],
        "store": "data/news.db",
        "poll_seconds": 300,
        "note": "Provider health updated on refresh; Yahoo is unofficial/delayed"
    }))
}

pub async fn news_refresh(State(state): State<AppState>) -> Json<serde_json::Value> {
    let health = state.news.refresh_all().await;
    Json(json!({
        "ok": true,
        "providers": health,
        "retrieved_at": Utc::now(),
    }))
}

pub async fn economic_calendar(State(state): State<AppState>) -> Json<serde_json::Value> {
    let now = Utc::now() - chrono::Duration::days(30);
    match state.news.store().upcoming_events(now, 100) {
        Ok(events) => Json(json!({"events": events, "count": events.len()})),
        Err(e) => Json(json!({"events": [], "error": e.to_string()})),
    }
}

pub async fn economic_calendar_upcoming(State(state): State<AppState>) -> Json<serde_json::Value> {
    let now = Utc::now();
    match state.news.store().upcoming_events(now, 20) {
        Ok(events) => {
            let prox = optiondesk_news_engine::proximity_hours(&events, now, 72);
            Json(json!({
                "events": events,
                "proximity": prox.map(|(name, hours)| json!({"name": name, "hours": hours})),
                "note": "Consensus values are never invented"
            }))
        }
        Err(e) => Json(json!({"events": [], "error": e.to_string()})),
    }
}

pub async fn ai_agents() -> Json<serde_json::Value> {
    Json(json!({
        "roles": [
            {"id": "technical", "status": "implemented"},
            {"id": "news", "status": "implemented"},
            {"id": "macro", "status": "implemented"},
            {"id": "risk", "status": "implemented"},
            {"id": "supervisor", "status": "implemented"}
        ],
        "model_default": "qwen3:4b-instruct",
        "concurrency_default": 1,
        "note": "Agents explain Rust evidence; they do not override risk or invent trades"
    }))
}

pub async fn intelligence_current(State(state): State<AppState>) -> Json<serde_json::Value> {
    let decision = research_snapshot(&state).map(|o| canonical_decision_json(&o));
    let news = state.news.store().list_news(10, 0.2).unwrap_or_default();
    let events = state
        .news
        .store()
        .upcoming_events(Utc::now(), 5)
        .unwrap_or_default();
    Json(json!({
        "decision": decision,
        "news_headlines": news,
        "upcoming_events": events,
        "live_options_eligibility": "BLOCKED",
        "note": "Intelligence snapshot is read-only; run POST /api/ai/analyze for Ollama"
    }))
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

async fn send_ws_text(
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    value: Value,
) -> bool {
    match serde_json::to_string(&value) {
        Ok(s) => sender.send(Message::Text(s.into())).await.is_ok(),
        Err(_) => false,
    }
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut market_rx = state.poller.subscribe();
    let mut research_rx = state.research.subscribe();

    let symbol = state.symbol.read().clone();
    let chart_tf = state.poller.chart_timeframe();
    if let Ok(snap) = cached_or_refresh_chart(&state, &symbol, chart_tf).await {
        let research = research_snapshot(&state);
        let payload = json!({
            "type": "market.snapshot",
            "payload": {
                "snapshot": pack_market_snapshot_json(&snap, research.as_ref()),
                "indicators": compute_snapshot(&snap.candles.candles),
                "decision": research.as_ref().map(canonical_decision_json),
            }
        });
        if !send_ws_text(&mut sender, payload).await {
            return;
        }
    }

    if let Some(out) = research_snapshot(&state) {
        let payload = json!({
            "type": "research.snapshot",
            "payload": out,
        });
        if !send_ws_text(&mut sender, payload).await {
            return;
        }
    }

    for ev in state.research.events_since(0) {
        let payload = json!({
            "type": "research.event",
            "seq": ev.seq,
            "payload": ev.payload,
        });
        if !send_ws_text(&mut sender, payload).await {
            return;
        }
    }

    let state_send = state.clone();
    let send_task = tokio::spawn(async move {
        let mut sender = sender;
        loop {
            tokio::select! {
                result = market_rx.recv() => {
                    match result {
                        Ok(ev) => {
                            let msg = match &ev {
                                MarketEvent::Snapshot(snap) => {
                                    let chart_tf = state_send.poller.chart_timeframe();
                                    let sym = state_send.symbol.read().clone();
                                    if snap.symbol != sym || snap.timeframe != chart_tf.as_str() {
                                        serde_json::to_string(&ev).ok()
                                    } else {
                                        let research = research_snapshot(&state_send);
                                        serde_json::to_string(&json!({
                                            "type": "market.snapshot",
                                            "payload": {
                                                "snapshot": pack_market_snapshot_json(snap, research.as_ref()),
                                                "indicators": compute_snapshot(&snap.candles.candles),
                                                "decision": research.as_ref().map(canonical_decision_json),
                                            }
                                        })).ok()
                                    }
                                }
                                _ => serde_json::to_string(&ev).ok(),
                            };
                            if let Some(msg) = msg {
                                if sender.send(Message::Text(msg.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    }
                }
                result = research_rx.recv() => {
                    match result {
                        Ok(ev) => {
                            let payload = json!({
                                "type": "research.event",
                                "seq": ev.seq,
                                "payload": ev.payload,
                            });
                            if let Ok(msg) = serde_json::to_string(&payload) {
                                if sender.send(Message::Text(msg.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    }
                }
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
                        apply_chart_timeframe_preference(&state, tf);
                        if let Err(e) = state.poller.refresh_chart(tf).await {
                            warn!(error = %e, "refresh_chart after timeframe change failed");
                        }
                    }
                }
            }
        }
    }
    send_task.abort();
}
