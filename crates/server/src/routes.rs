use std::str::FromStr;

use axum::extract::{Query, State, WebSocketUpgrade};
use axum::extract::ws::{Message, WebSocket};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use optiondesk_ai_providers::{AiRuntimeSettings, MarketContextPayload};
use optiondesk_core::{DataState, Timeframe};
use optiondesk_indicators::compute_snapshot;
use serde::Deserialize;
use serde_json::json;
use tracing::warn;

use crate::risk::{self, RiskRequest};
use crate::state::AppState;
use crate::strategies::{classify_regime, evaluate_strategies, to_signal_states};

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
            let strategies = evaluate_strategies(&snap.candles.candles, &ind, snap.provenance.state);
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
    strategies_handler(State(state)).await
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
    let regime = classify_regime(&ind, &snap.candles.candles);
    let strategies = evaluate_strategies(&snap.candles.candles, &ind, snap.provenance.state);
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
        regime: Some(format!("{regime:?}")),
        signals: strategies
            .iter()
            .map(|s| format!("{} {:?}", s.strategy, s.direction))
            .collect(),
        news_headlines: vec![],
        provenance_warnings: snap.provenance.warnings.clone(),
        data_timestamp: snap.provenance.exchange_timestamp,
    };
    let bundle = state.ai.analyze(ctx).await;
    Json(serde_json::to_value(bundle).unwrap_or(json!({})))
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
