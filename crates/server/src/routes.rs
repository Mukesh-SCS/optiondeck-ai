use std::str::FromStr;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use optiondesk_ai_providers::{
    rsi_evidence, AiRuntimeSettings, AnalysisMode, MarketContextPayload,
};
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
    // Per-client visual preference: subscribe without forcing other clients off their TF.
    *state.timeframe.write() = tf;
    state.poller.subscribe_chart_timeframe(tf);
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
    let research = state.research.worker_health();
    let tf_health: serde_json::Map<String, Value> = state
        .cache
        .tf_health_snapshot()
        .into_iter()
        .map(|(k, h)| {
            (
                k,
                json!({
                    "healthy": h.healthy,
                    "last_success_at": h.last_success_at,
                    "last_exchange_update": h.last_exchange_update,
                    "last_error": h.last_error,
                }),
            )
        })
        .collect();
    Json(json!({
        "ok": true,
        "service": "optiondesk-ai",
        "market_provider": state.config.market_data.provider,
        "last_successful_update": last,
        "last_error": err,
        "live_execution_enabled": state.config.trading.live_execution_enabled,
        "strategy_timeframe": Timeframe::M5.as_str(),
        "chart_timeframe_default": state.poller.chart_timeframe().as_str(),
        "m5_poll_interval_ms": state.poller.last_m5_interval_ms(),
        "poll_target_seconds": state.config.market_data.poll_interval_seconds,
        "provider_tf_health": tf_health,
        "research_worker": {
            "running": research.running,
            "last_candle_eval_at": research.last_candle_eval_at,
            "last_lifecycle_heartbeat_at": research.last_lifecycle_heartbeat_at,
            "last_setup_bar": research.last_setup_bar,
            "lag_recoveries": research.lag_recoveries,
            "persistence_degraded": research.persistence_degraded,
        },
        "session_token_required": state.require_session_token,
        "forward_test_log": state.forward_log.path_hint(),
        "data_dir": state.data_dir.display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
        "note": "Yahoo Finance is delayed/unofficial — never classified as verified LIVE",
    }))
}

pub async fn session_bootstrap(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    if !crate::security::host_is_loopback(&headers) {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    if !crate::security::origin_allowed(&headers, &state.allowed_origins) {
        return Err(axum::http::StatusCode::FORBIDDEN);
    }
    Ok(Json(json!({
        "token": state.session_token.as_str(),
        "header": crate::security::SESSION_HEADER,
        "note": "Per-instance token for mutating APIs and WebSocket; do not share"
    })))
}

pub async fn workspace_get(State(state): State<AppState>) -> Json<serde_json::Value> {
    let path = state.data_dir.join("workspace_prefs.json");
    match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<Value>(&raw) {
            Ok(v) => Json(json!({ "ok": true, "prefs": v, "source": "appdata" })),
            Err(e) => Json(json!({ "ok": false, "error": e.to_string(), "prefs": null })),
        },
        Err(_) => Json(json!({ "ok": true, "prefs": null, "source": "defaults" })),
    }
}

pub async fn workspace_put(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Json<serde_json::Value> {
    let path = state.data_dir.join("workspace_prefs.json");
    match serde_json::to_string_pretty(&body) {
        Ok(raw) => match std::fs::write(&path, raw) {
            Ok(()) => {
                state.forward_log.append(
                    "workspace.saved",
                    json!({ "path": path.display().to_string() }),
                );
                Json(json!({ "ok": true, "path": path.display().to_string() }))
            }
            Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
        },
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

pub async fn forward_test_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "ok": true,
        "log_path": state.forward_log.path_hint(),
        "note": "Append-only JSONL of research decisions and provider quality; not rewritten after the fact"
    }))
}

pub async fn diagnostics(State(state): State<AppState>) -> Json<serde_json::Value> {
    let data_dir = state.data_dir.clone();
    let mut files = Vec::new();
    let mut total_bytes: u64 = 0;
    if let Ok(rd) = std::fs::read_dir(&data_dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            // Never list credential-bearing filenames with contents; only sizes.
            if name.eq_ignore_ascii_case(".env")
                || name.contains("secret")
                || name.contains("token")
                || name.ends_with(".key")
            {
                files.push(json!({
                    "name": name,
                    "bytes": null,
                    "note": "sensitive path — size omitted"
                }));
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    let len = meta.len();
                    total_bytes = total_bytes.saturating_add(len);
                    files.push(json!({ "name": name, "bytes": len }));
                }
            }
        }
    }
    let ai = state.ai_settings.get();
    let gemini = state.ai.registry().gemini_key_status();
    Json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "git_sha": option_env!("OPTIONDESK_GIT_SHA").unwrap_or("unknown"),
        "data_dir": data_dir.display().to_string(),
        "storage_bytes": total_bytes,
        "files": files,
        "ai": {
            "provider": ai.provider,
            "model": ai.model,
            "analysis_mode": ai.analysis_mode,
            "cloud_opt_in": ai.cloud_opt_in,
            "gemini_configured": gemini.configured,
            "gemini_source": gemini.source,
            "gemini_masked": gemini.masked,
        },
        "market": {
            "symbol": state.symbol.read().clone(),
            "poll_interval_seconds": state.config.market_data.poll_interval_seconds,
            "provider": state.config.market_data.provider,
            "mode": state.config.market_data.mode,
        },
        "forward_test_log": state.forward_log.path_hint(),
        "session_token_required": state.require_session_token,
        "note": "Diagnostic report excludes raw API keys and session tokens"
    }))
}

pub async fn storage_clear_cache(
    State(state): State<AppState>,
) -> Json<serde_json::Value> {
    // Only clear AI analysis cache on disk if present — never wipe SQLite research/news DBs here.
    let cache_path = state.data_dir.join("ai_analysis_cache.json");
    let removed = if cache_path.exists() {
        match std::fs::remove_file(&cache_path) {
            Ok(()) => true,
            Err(e) => {
                return Json(json!({ "ok": false, "error": e.to_string() }));
            }
        }
    } else {
        false
    };
    Json(json!({
        "ok": true,
        "removed_ai_cache_file": removed,
        "note": "Research/news SQLite databases were not modified"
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
    let gemini = state.ai.registry().gemini_key_status();
    match state
        .ai
        .registry()
        .connection_status_for(&settings.provider)
        .await
    {
        Ok(mut status) => {
            status.active_model = if settings.provider.eq_ignore_ascii_case("gemini") {
                settings.gemini_model.clone()
            } else {
                settings.model.clone()
            };
            status.embedding_model = settings.embedding_model.clone();
            let mut v = serde_json::to_value(status).unwrap_or(json!({}));
            if let Some(obj) = v.as_object_mut() {
                obj.insert("analysis_mode".into(), json!(settings.analysis_mode));
                obj.insert("cloud_opt_in".into(), json!(settings.cloud_opt_in));
                obj.insert(
                    "gemini_key".into(),
                    json!({
                        "configured": gemini.configured,
                        "source": gemini.source,
                        "masked": gemini.masked,
                    }),
                );
            }
            Json(v)
        }
        Err(e) => Json(json!({
            "provider": settings.provider,
            "connected": false,
            "message": e.to_string(),
            "active_model": settings.model,
            "gemini_key": {
                "configured": gemini.configured,
                "source": gemini.source,
                "masked": gemini.masked,
            }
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
    let prev = state.ai_settings.get();
    let updated = state.ai_settings.update(|s| *s = body);
    // Refresh provider clients when switching providers or endpoints.
    if updated.provider != prev.provider {
        let _ = state.ai.registry().switch_provider(&updated.provider);
    } else if updated.provider.eq_ignore_ascii_case("ollama") {
        state.ai.registry().refresh_ollama();
    } else if updated.provider.eq_ignore_ascii_case("gemini") {
        let _ = state.ai.registry().refresh_gemini();
    }
    Json(state.ai_settings.get())
}

#[derive(Debug, Deserialize)]
pub struct ProviderSwitchRequest {
    pub provider: String,
}

pub async fn ai_provider_switch(
    State(state): State<AppState>,
    Json(body): Json<ProviderSwitchRequest>,
) -> Json<serde_json::Value> {
    match state.ai.registry().switch_provider(&body.provider) {
        Ok(name) => {
            let settings = state.ai_settings.get();
            Json(json!({
                "ok": true,
                "provider": name,
                "model": settings.model,
                "gemini_model": settings.gemini_model,
                "cloud_opt_in": settings.cloud_opt_in,
            }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

pub async fn ai_gemini_secret_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let status = state.ai.registry().gemini_key_status();
    Json(json!({
        "configured": status.configured,
        "source": status.source,
        "masked": status.masked,
        // Never include the raw key.
    }))
}

#[derive(Debug, Deserialize)]
pub struct GeminiSecretPut {
    pub api_key: String,
}

pub async fn ai_gemini_secret_put(
    State(state): State<AppState>,
    Json(body): Json<GeminiSecretPut>,
) -> Json<serde_json::Value> {
    match state.ai.registry().store_gemini_key(&body.api_key) {
        Ok(()) => {
            let status = state.ai.registry().gemini_key_status();
            Json(json!({
                "ok": true,
                "configured": status.configured,
                "source": status.source,
                "masked": status.masked,
            }))
        }
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

pub async fn ai_gemini_secret_delete(State(state): State<AppState>) -> Json<serde_json::Value> {
    match state.ai.registry().clear_gemini_key() {
        Ok(()) => Json(json!({ "ok": true, "configured": false })),
        Err(e) => Json(json!({ "ok": false, "error": e.to_string() })),
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct AiTestConnectionBody {
    #[serde(default)]
    pub provider: Option<String>,
}

pub async fn ai_test_connection(
    State(state): State<AppState>,
    Json(body): Json<AiTestConnectionBody>,
) -> Json<serde_json::Value> {
    let requested = body
        .provider
        .filter(|p| !p.trim().is_empty());
    let provider = requested.unwrap_or_else(|| state.ai_settings.get().provider);
    // Test the requested provider without requiring a prior Save click.
    match state.ai.registry().connection_status_for(&provider).await {
        Ok(mut s) => {
            s.provider = provider.clone();
            let settings = state.ai_settings.get();
            if provider.eq_ignore_ascii_case("gemini") {
                s.active_model = settings.gemini_model.clone();
                s.embedding_model.clear();
            } else if provider.eq_ignore_ascii_case("ollama") {
                s.active_model = settings.model.clone();
                s.embedding_model = settings.embedding_model.clone();
            }
            let mut v = serde_json::to_value(s).unwrap_or(json!({}));
            if let Some(obj) = v.as_object_mut() {
                obj.insert("tested_provider".into(), json!(provider));
                obj.insert(
                    "active_settings_provider".into(),
                    json!(settings.provider),
                );
            }
            Json(v)
        }
        Err(e) => Json(json!({
            "connected": false,
            "provider": provider,
            "message": e.to_string()
        })),
    }
}

pub async fn ai_test_inference(State(state): State<AppState>) -> Json<serde_json::Value> {
    let cfg = state.ai_settings.get();
    if cfg.provider.eq_ignore_ascii_case("gemini") && !cfg.cloud_opt_in {
        return Json(json!({
            "ok": false,
            "error": "Enable cloud_opt_in before Gemini inference tests",
            "decision": "BLOCKED"
        }));
    }
    let model = if cfg.provider.eq_ignore_ascii_case("gemini") {
        cfg.gemini_model.clone()
    } else {
        cfg.model.clone()
    };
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
        evidence_snapshot_id: "test-connection".into(),
        completed_candle_timestamp: None,
        canonical_strategy_timeframe: "5m".into(),
        system_instructions: "Connection test only".into(),
        skill_guidance: String::new(),
        technical_evidence: vec![],
        news_evidence: vec![],
        economic_evidence: vec![],
        risk_evidence: vec![],
        news_feed_note: "Connection test — no news feed".into(),
        triggers: optiondesk_ai_providers::AgentTriggerFlags {
            technical: true,
            ..Default::default()
        },
    };
    match state
        .ai
        .provider()
        .analyze_agent(
            "technical",
            &model,
            &ctx,
            cfg.temperature,
            cfg.timeout_seconds.min(45),
        )
        .await
    {
        Ok((analysis, latency_ms)) => Json(json!({
            "ok": true,
            "provider": cfg.provider,
            "model": model,
            "latency_ms": latency_ms,
            "analysis": analysis,
            "decision": "BLOCKED"
        })),
        Err(e) => Json(json!({
            "ok": false,
            "provider": cfg.provider,
            "model": model,
            "error": e.to_string(),
            "decision": "BLOCKED"
        })),
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct AnalyzeQuery {
    pub mode: Option<String>,
}

pub async fn ai_analyze(
    State(state): State<AppState>,
    Query(q): Query<AnalyzeQuery>,
) -> Json<serde_json::Value> {
    let symbol = state.symbol.read().clone();
    // Canonical AI context always uses M5 strategy feed — never the visual chart TF.
    let Some(snap) = state.cache.get(&symbol, Timeframe::M5) else {
        return Json(json!({
            "ok": false,
            "error": "No validated canonical 5m market snapshot available",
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
    let analysis_ts = Utc::now();
    let news_items = state
        .news
        .store()
        .list_news(15, 0.15)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.first_observed_at <= analysis_ts)
        .collect::<Vec<_>>();
    let econ = state
        .news
        .store()
        .upcoming_events(analysis_ts, 15)
        .unwrap_or_default();

    let news_evidence: Vec<optiondesk_ai_providers::NewsEvidenceItem> = news_items
        .iter()
        .map(|n| optiondesk_ai_providers::NewsEvidenceItem {
            news_id: n.news_id.clone(),
            publisher: n.publisher.clone(),
            headline: n.headline.clone(),
            source_url: n.source_url.clone(),
            published_at: n.published_at,
            first_observed_at: Some(n.first_observed_at),
            spy_relevance_score: n.spy_relevance_score,
        })
        .collect();
    let news_feed_note = if news_evidence.is_empty() {
        "No validated news rows in SQLite at analysis timestamp — absence is not proof that no important events occurred".into()
    } else {
        format!(
            "{} validated news item(s) available at analysis timestamp",
            news_evidence.len()
        )
    };
    let economic_evidence: Vec<optiondesk_ai_providers::EconomicEvidenceItem> = econ
        .iter()
        .map(|e| optiondesk_ai_providers::EconomicEvidenceItem {
            event_id: e.event_id.clone(),
            name: e.name.clone(),
            scheduled_at: e.scheduled_at,
            release_status: format!("{:?}", e.release_status),
            scheduled_status: format!("{:?}", e.scheduled_status),
            official_url: e.official_url.clone(),
            relevance: e.relevance.clone(),
        })
        .collect();

    let completed_candle = snap
        .candles
        .candles
        .iter()
        .rev()
        .find(|c| !c.incomplete)
        .map(|c| c.time);
    // Cache identity uses market evidence only — not wall-clock request time.
    let evidence_snapshot_id = {
        use sha2::{Digest, Sha256};
        let raw = format!(
            "{}|{}|{:?}|{:?}|{:?}",
            symbol,
            Timeframe::M5.as_str(),
            completed_candle,
            snap.provenance.exchange_timestamp,
            snap.quote.price,
        );
        hex::encode(Sha256::digest(raw.as_bytes()))[..24].to_string()
    };

    let risk_evidence = {
        let mut v = vec![
            format!("data_state={}", snap.provenance.state.as_str()),
            "live_options_recommendation=BLOCKED".into(),
        ];
        if let Some(d) = decision {
            v.push(format!(
                "eligibility={} directional={:?}",
                d.live_options_eligibility, d.directional_state
            ));
            if let Some(c) = &d.conflict_explanation {
                v.push(format!("conflict={c}"));
            }
        }
        v.extend(snap.provenance.warnings.iter().cloned());
        v
    };

    let technical_evidence = research
        .as_ref()
        .map(|o| {
            o.scan
                .hits
                .iter()
                .flat_map(|h| h.supporting_evidence.iter().map(|e| e.text.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let deterministic = json!({
        "decision": decision,
        "eligibility": research.as_ref().map(|o| &o.eligibility),
        "entry": research.as_ref().map(|o| &o.entry),
        "plans": research.as_ref().map(|o| &o.plans),
        "scan_hits": research.as_ref().map(|o| &o.scan.hits),
        "setup_bar_minutes": research.as_ref().map(|o| o.setup_bar_minutes).unwrap_or(CANONICAL_SETUP_MINUTES),
        "evidence_snapshot_id": evidence_snapshot_id,
        "canonical_strategy_timeframe": Timeframe::M5.as_str(),
        "completed_candle_timestamp": completed_candle,
        "live_recommendation": false,
    });

    let ctx = MarketContextPayload {
        symbol: snap.symbol.clone(),
        timeframe: Timeframe::M5.as_str().into(),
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
        news_headlines: news_evidence
            .iter()
            .map(|n| format!("[{}] {} ({})", n.publisher, n.headline, n.source_url))
            .collect(),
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
        evidence_snapshot_id: evidence_snapshot_id.clone(),
        completed_candle_timestamp: completed_candle,
        canonical_strategy_timeframe: Timeframe::M5.as_str().into(),
        system_instructions:
            "Explain deterministic Rust results only. Do not invent entries or approve trades."
                .into(),
        skill_guidance: skill_hint.chars().take(1200).collect(),
        technical_evidence,
        news_evidence,
        economic_evidence,
        risk_evidence,
        news_feed_note,
        triggers: optiondesk_ai_providers::AgentTriggerFlags {
            technical: true,
            news: true,
            macro_agent: true,
            risk: true,
            supervisor: true,
        },
    };

    let mode = q
        .mode
        .as_deref()
        .map(AnalysisMode::parse)
        .unwrap_or_else(|| state.ai_settings.mode());
    let bundle = state.ai.analyze_with_mode(ctx, Some(mode)).await;
    let mut out = serde_json::to_value(bundle).unwrap_or(json!({}));
    if let Some(obj) = out.as_object_mut() {
        obj.insert("analysis_mode".into(), json!(mode.as_str()));
        obj.insert("deterministic".into(), deterministic);
        obj.insert(
            "note".into(),
            json!("Canonical 5m evidence only; Ollama explains Rust results; chart TF does not change AI context"),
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
    crate::companion::publish_news(&state.companion, &state.news);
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
    // Scaffold only — never claims verified options quotes.
    Json(serde_json::to_value(crate::paper::PaperPositionsResponse::default()).unwrap_or(json!({})))
}

pub async fn journal() -> Json<serde_json::Value> {
    unimplemented_endpoint("/api/journal").await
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

pub async fn ws_market(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    req: axum::http::Request<axum::body::Body>,
) -> impl IntoResponse {
    let headers = req.headers().clone();
    let query = req.uri().query().map(|s| s.to_string());
    if let Err(status) = crate::security::validate_ws_upgrade(&headers, query.as_deref(), &state) {
        return status.into_response();
    }
    ws.on_upgrade(move |socket| handle_ws(socket, state))
        .into_response()
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut market_rx = state.poller.subscribe();
    let mut research_rx = state.research.subscribe();
    let mut companion_rx = state.companion.subscribe();
    let mut ai_progress_rx = state.ai.subscribe_progress();

    let symbol = state.symbol.read().clone();
    // Per-connection chart TF — independent of other browser clients.
    let client_tf = std::sync::Arc::new(parking_lot::RwLock::new(state.poller.chart_timeframe()));
    {
        let tf = *client_tf.read();
        state.poller.subscribe_chart_timeframe(tf);
        if let Ok(snap) = cached_or_refresh_chart(&state, &symbol, tf).await {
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
                state.poller.unsubscribe_chart_timeframe(tf);
                return;
            }
        }
    }

    if let Some(out) = research_snapshot(&state) {
        let payload = json!({
            "type": "research.snapshot",
            "payload": out,
        });
        if !send_ws_text(&mut sender, payload).await {
            state.poller.unsubscribe_chart_timeframe(*client_tf.read());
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
            state.poller.unsubscribe_chart_timeframe(*client_tf.read());
            return;
        }
    }

    {
        let snap = state.companion.snapshot();
        let payload = json!({
            "type": "companion.state.changed",
            "payload": snap,
        });
        if !send_ws_text(&mut sender, payload).await {
            state.poller.unsubscribe_chart_timeframe(*client_tf.read());
            return;
        }
    }

    let state_send = state.clone();
    let client_tf_send = client_tf.clone();
    let send_task = tokio::spawn(async move {
        let mut sender = sender;
        loop {
            tokio::select! {
                result = market_rx.recv() => {
                    match result {
                        Ok(ev) => {
                            let msg = match &ev {
                                MarketEvent::Snapshot(snap) => {
                                    let chart_tf = *client_tf_send.read();
                                    let sym = state_send.symbol.read().clone();
                                    if snap.symbol != sym || snap.timeframe != chart_tf.as_str() {
                                        // Other TF updates — forward raw status only (not chart replace)
                                        if snap.timeframe == Timeframe::M5.as_str() {
                                            serde_json::to_string(&json!({
                                                "type": "strategy.feed",
                                                "payload": {
                                                    "timeframe": snap.timeframe,
                                                    "provenance": snap.provenance,
                                                    "quote": snap.quote,
                                                }
                                            })).ok()
                                        } else {
                                            None
                                        }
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
                result = companion_rx.recv() => {
                    match result {
                        Ok(ev) => {
                            let type_name = match ev.kind {
                                optiondesk_companion_engine::CompanionEventKind::StateChanged => "companion.state.changed",
                                optiondesk_companion_engine::CompanionEventKind::AlertCreated => "companion.alert.created",
                                optiondesk_companion_engine::CompanionEventKind::AlertAcknowledged => "companion.alert.acknowledged",
                                optiondesk_companion_engine::CompanionEventKind::AnalysisStarted => "companion.analysis.started",
                                optiondesk_companion_engine::CompanionEventKind::AnalysisCompleted => "companion.analysis.completed",
                                optiondesk_companion_engine::CompanionEventKind::MessageCreated => "companion.message.created",
                                optiondesk_companion_engine::CompanionEventKind::ProviderChanged => "companion.provider.changed",
                                optiondesk_companion_engine::CompanionEventKind::SessionSummary => "companion.session.summary",
                                optiondesk_companion_engine::CompanionEventKind::SettingsChanged => "companion.settings.changed",
                            };
                            let payload = json!({
                                "type": type_name,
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
                result = ai_progress_rx.recv() => {
                    match result {
                        Ok(ev) => {
                            let payload = json!({
                                "type": "ai.agent.progress",
                                "payload": ev,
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
                        let prev = *client_tf.read();
                        if prev != tf {
                            state.poller.unsubscribe_chart_timeframe(prev);
                            *client_tf.write() = tf;
                            apply_chart_timeframe_preference(&state, tf);
                        }
                        if let Err(e) = state.poller.refresh_chart(tf).await {
                            warn!(error = %e, "refresh_chart after timeframe change failed");
                        }
                    }
                }
            }
        }
    }
    state.poller.unsubscribe_chart_timeframe(*client_tf.read());
    send_task.abort();
}

pub async fn companion_status(State(state): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(state.companion.snapshot()).unwrap_or(json!({})))
}

pub async fn companion_alerts(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "alerts": state.companion.list_alerts(50) }))
}

pub async fn companion_settings_get(State(state): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(state.companion.settings().get()).unwrap_or(json!({})))
}

pub async fn companion_settings_put(
    State(state): State<AppState>,
    Json(body): Json<optiondesk_companion_engine::CompanionSettings>,
) -> Result<Json<Value>, (axum::http::StatusCode, String)> {
    match state.companion.update_settings(body) {
        Ok(next) => Ok(Json(serde_json::to_value(next).unwrap_or(json!({})))),
        Err(e) => Err((axum::http::StatusCode::BAD_REQUEST, e)),
    }
}

#[derive(Debug, Deserialize)]
pub struct CompanionChatRequest {
    pub message: String,
    /// When true, attempt Level-2 explanation via configured provider using immutable evidence only.
    #[serde(default)]
    pub explain: bool,
}

pub async fn companion_chat(
    State(state): State<AppState>,
    Json(body): Json<CompanionChatRequest>,
) -> Json<Value> {
    let snap = state.companion.snapshot();
    let snap_v = serde_json::to_value(&snap).unwrap_or(json!({}));
    let research = research_snapshot(&state);
    let evidence = json!({
        "companion": snap_v,
        "decision": research.as_ref().map(|o| &o.decision),
        "eligibility": research.as_ref().map(|o| &o.eligibility),
        "selected_signal_id": research.as_ref().and_then(|o| o.decision.selected_signal_id.clone()),
        "plans": research.as_ref().map(|o| &o.plans),
        "note": "Immutable evidence snapshot. Do not invent prices, contracts, or win probabilities. Never change risk decisions.",
    });
    let level1 = optiondesk_companion_engine::CompanionMonitor::deterministic_chat(
        &snap_v,
        &body.message,
    );

    let mut level = 1u8;
    let mut reply = level1.clone();
    let mut fallback_reason: Option<String> = None;

    if body.explain {
        let cfg = state.ai_settings.get();
        let cloud_ok = !cfg.provider.eq_ignore_ascii_case("gemini") || cfg.cloud_opt_in;
        if !cfg.enabled {
            fallback_reason = Some("AI disabled — Level-1 only".into());
        } else if !cloud_ok {
            fallback_reason = Some("Gemini cloud opt-in required — Level-1 only".into());
        } else {
            let provider = state.ai.provider();
            let model = if cfg.provider.eq_ignore_ascii_case("gemini") {
                cfg.gemini_model.clone()
            } else {
                cfg.model.clone()
            };
            let system = "You are Dash, OptionDesk companion. Explain ONLY the supplied JSON evidence. Cite signal IDs, data_quality, conflicting evidence and missing requirements. Never invent prices, option premiums, or probabilities. Never override risk blocks. Reply as plain text under 120 words.";
            let user = format!(
                "User question: {}\n\nEvidence snapshot:\n{}\n\nLevel-1 answer (must remain consistent):\n{}",
                body.message,
                evidence,
                level1
            );
            match provider
                .generate_json(&model, system, &user, 0.1, cfg.timeout_seconds.max(10))
                .await
            {
                Ok((value, _)) => {
                    if let Some(text) = value
                        .get("reply")
                        .or_else(|| value.get("summary"))
                        .or_else(|| value.get("explanation"))
                        .and_then(|v| v.as_str())
                    {
                        level = 2;
                        reply = text.to_string();
                    } else if let Some(text) = value.as_str() {
                        level = 2;
                        reply = text.to_string();
                    } else {
                        // Some providers return free-form text inside a single field.
                        reply = format!(
                            "{level1}\n\n(Level-2 provider returned unstructured JSON; kept Level-1.)"
                        );
                        fallback_reason = Some("unstructured provider JSON".into());
                    }
                }
                Err(e) => {
                    fallback_reason = Some(format!("provider unavailable: {e}"));
                }
            }
        }
    }

    state.companion.publish(
        optiondesk_companion_engine::CompanionEventKind::MessageCreated,
        json!({ "role": "dash", "text": reply, "level": level }),
    );
    Json(json!({
        "ok": true,
        "level": level,
        "reply": reply,
        "level1": level1,
        "fallback_reason": fallback_reason,
        "market_intel": snap.market_intel,
        "signal_id": snap.last_signal_id,
        "data_quality": snap.data_quality,
        "evidence_refs": {
            "selected_signal_id": research.as_ref().and_then(|o| o.decision.selected_signal_id.clone()),
            "live_options_ok": research.as_ref().map(|o| o.eligibility.live_options_ok),
        },
    }))
}

pub async fn companion_analyze(State(state): State<AppState>) -> Json<Value> {
    // Explicit analyze stays Level-1 by default; specialist AI uses /api/ai/analyze.
    let snap = state.companion.snapshot();
    state.companion.publish(
        optiondesk_companion_engine::CompanionEventKind::AnalysisCompleted,
        json!({
            "level": 1,
            "market_intel": snap.market_intel,
            "bubble": snap.bubble,
            "note": "Level-1 deterministic summary. Use AI Analyze for specialist agents.",
        }),
    );
    Json(json!({
        "ok": true,
        "level": 1,
        "snapshot": snap,
    }))
}

#[derive(Debug, Deserialize)]
pub struct CompanionAckRequest {
    pub alert_id: String,
}

pub async fn companion_alert_ack(
    State(state): State<AppState>,
    Json(body): Json<CompanionAckRequest>,
) -> Json<Value> {
    let ok = state.companion.acknowledge_alert(&body.alert_id);
    Json(json!({ "ok": ok }))
}

pub async fn companion_history_clear(State(state): State<AppState>) -> Json<Value> {
    match state.companion.clear_history() {
        Ok(()) => Json(json!({ "ok": true })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

pub async fn companion_position_reset(State(state): State<AppState>) -> Json<Value> {
    match state.companion.reset_position() {
        Ok(()) => Json(json!({ "ok": true, "snapshot": state.companion.snapshot() })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}
