//! Central research worker: new-candle evaluation + clock-driven lifecycle heartbeat.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use optiondesk_core::{Candle, DataState, MarketSession, Timeframe};
use optiondesk_skill_engine::{
    run_pipeline, EvaluationClocks, PipelineOutput, PipelineParams, SignalStore, SkillRegistry,
    CANONICAL_SETUP_MINUTES,
};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct ResearchEvent {
    pub seq: u64,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct ResearchWorkerHealth {
    pub running: bool,
    pub last_candle_eval_at: Option<chrono::DateTime<Utc>>,
    pub last_lifecycle_heartbeat_at: Option<chrono::DateTime<Utc>>,
    pub last_setup_bar: Option<i64>,
    pub lag_recoveries: u64,
    pub persistence_degraded: Option<String>,
}

pub struct ResearchEngine {
    pub registry: SkillRegistry,
    pub store: SignalStore,
    last_output: Mutex<Option<PipelineOutput>>,
    event_log: Mutex<VecDeque<ResearchEvent>>,
    seq: AtomicU64,
    tx: broadcast::Sender<ResearchEvent>,
    /// Last finalized setup bar open time that triggered a **full** strategy rescan.
    last_setup_bar: Mutex<Option<i64>>,
    persistence_degraded: Mutex<Option<String>>,
    worker_running: AtomicBool,
    last_candle_eval_at: Mutex<Option<chrono::DateTime<Utc>>>,
    last_lifecycle_heartbeat_at: Mutex<Option<chrono::DateTime<Utc>>>,
    lag_recoveries: AtomicU64,
}

const EVENT_LOG_CAP: usize = 512;

impl ResearchEngine {
    pub fn new(skills_dir: PathBuf, db_path: PathBuf) -> Result<Self, String> {
        let registry = SkillRegistry::load_production(&skills_dir)
            .map_err(|e| format!("skill registry invalid — refusing silent empty init: {e}"))?;
        info!(skills = registry.len(), "skill registry loaded");
        let store = SignalStore::open(&db_path).map_err(|e| e.to_string())?;
        let (tx, _) = broadcast::channel(256);
        Ok(Self {
            registry,
            store,
            last_output: Mutex::new(None),
            event_log: Mutex::new(VecDeque::with_capacity(EVENT_LOG_CAP)),
            seq: AtomicU64::new(0),
            tx,
            last_setup_bar: Mutex::new(None),
            persistence_degraded: Mutex::new(None),
            worker_running: AtomicBool::new(false),
            last_candle_eval_at: Mutex::new(None),
            last_lifecycle_heartbeat_at: Mutex::new(None),
            lag_recoveries: AtomicU64::new(0),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ResearchEvent> {
        self.tx.subscribe()
    }

    pub fn snapshot(&self) -> Option<PipelineOutput> {
        self.last_output.lock().clone()
    }

    pub fn persistence_status(&self) -> Option<String> {
        self.persistence_degraded.lock().clone()
    }

    pub fn worker_health(&self) -> ResearchWorkerHealth {
        ResearchWorkerHealth {
            running: self.worker_running.load(Ordering::SeqCst),
            last_candle_eval_at: *self.last_candle_eval_at.lock(),
            last_lifecycle_heartbeat_at: *self.last_lifecycle_heartbeat_at.lock(),
            last_setup_bar: *self.last_setup_bar.lock(),
            lag_recoveries: self.lag_recoveries.load(Ordering::SeqCst),
            persistence_degraded: self.persistence_status(),
        }
    }

    pub fn events_since(&self, after_seq: u64) -> Vec<ResearchEvent> {
        self.event_log
            .lock()
            .iter()
            .filter(|e| e.seq > after_seq)
            .cloned()
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_canonical(
        &self,
        symbol: &str,
        setup_candles: &[Candle],
        optional_m1: Option<Vec<Candle>>,
        data_state: DataState,
        session: MarketSession,
        quote_age_secs: Option<i64>,
        clocks: EvaluationClocks,
    ) -> PipelineOutput {
        let out = run_pipeline(
            setup_candles,
            &PipelineParams {
                symbol: symbol.into(),
                bar_minutes: CANONICAL_SETUP_MINUTES,
                evaluation_clock: clocks.evaluation_clock,
                data_state,
                session,
                quote_age_secs,
                options_quotes_verified: false,
                signal_max_age_secs: 6 * 3600,
                persist: true,
                optional_m1,
            },
            Some(&self.store),
        );
        if let Some(ref err) = out.persistence_error {
            warn!(error = %err, "research persistence degraded");
            *self.persistence_degraded.lock() = Some(err.clone());
        } else {
            *self.persistence_degraded.lock() = None;
        }
        *self.last_output.lock() = Some(out.clone());
        out
    }

    /// Full strategy evaluation when a new completed setup bar appears.
    #[allow(clippy::too_many_arguments)]
    pub fn on_setup_feed_update(
        &self,
        symbol: &str,
        setup_candles: &[Candle],
        optional_m1: Option<Vec<Candle>>,
        data_state: DataState,
        session: MarketSession,
        quote_age_secs: Option<i64>,
        historical_clock: Option<chrono::DateTime<Utc>>,
    ) -> Option<PipelineOutput> {
        let clocks = match historical_clock {
            Some(c) => EvaluationClocks::historical(c),
            None => EvaluationClocks::live(None),
        };

        let completed_marker = setup_candles
            .iter()
            .rev()
            .find(|c| {
                optiondesk_skill_engine::is_candle_complete(
                    c,
                    CANONICAL_SETUP_MINUTES,
                    clocks.evaluation_clock,
                )
            })
            .map(|c| c.time);

        if let Some(marker) = completed_marker {
            let mut last = self.last_setup_bar.lock();
            if *last == Some(marker) {
                // Same bar — do not duplicate strategy scan; lifecycle uses heartbeat.
                return self.snapshot();
            }
            *last = Some(marker);
        }

        let out = self.evaluate_canonical(
            symbol,
            setup_candles,
            optional_m1,
            data_state,
            session,
            quote_age_secs,
            clocks,
        );
        *self.last_candle_eval_at.lock() = Some(Utc::now());
        self.publish_from_output(&out, data_state, session);
        Some(out)
    }

    /// Clock-driven lifecycle / risk reevaluation without requiring a new candle.
    /// Does not advance `last_setup_bar`, so subsequent new bars still trigger full scans.
    #[allow(clippy::too_many_arguments)]
    pub fn lifecycle_heartbeat(
        &self,
        symbol: &str,
        setup_candles: &[Candle],
        optional_m1: Option<Vec<Candle>>,
        data_state: DataState,
        session: MarketSession,
        quote_age_secs: Option<i64>,
    ) -> PipelineOutput {
        let clocks = EvaluationClocks::live(None);
        let out = self.evaluate_canonical(
            symbol,
            setup_candles,
            optional_m1,
            data_state,
            session,
            quote_age_secs,
            clocks,
        );
        *self.last_lifecycle_heartbeat_at.lock() = Some(Utc::now());
        self.publish_from_output(&out, data_state, session);
        out
    }

    fn publish(&self, payload: Value) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let mut payload = payload;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("seq".into(), json!(seq));
        }
        let ev = ResearchEvent { seq, payload };
        {
            let mut log = self.event_log.lock();
            if log.len() >= EVENT_LOG_CAP {
                log.pop_front();
            }
            log.push_back(ev.clone());
        }
        let _ = self.tx.send(ev);
    }

    fn publish_from_output(
        &self,
        out: &PipelineOutput,
        quality: DataState,
        session: MarketSession,
    ) {
        let d = &out.decision;
        let plan = d.trade_plan.as_ref().filter(|p| {
            Some(&p.signal_id) == d.selected_signal_id.as_ref()
                && p.plan_expiration > d.evaluated_at
                && p.trigger_timestamp <= d.evaluated_at
                && p.reference_entry_price.is_finite()
                && p.reference_entry_price > 0.0
                && p.structural_invalidation.is_finite()
                && p.structural_invalidation > 0.0
                && matches!(
                    (d.directional_state, p.direction),
                    (
                        optiondesk_skill_engine::DirectionalState::WatchCall,
                        optiondesk_skill_engine::Direction::Bullish
                    ) | (
                        optiondesk_skill_engine::DirectionalState::WatchPut,
                        optiondesk_skill_engine::Direction::Bearish
                    )
                )
        });
        let mut facts = Vec::new();
        if let Some(p) = plan {
            facts.push(format!(
                "{} reference ${:.2} · invalidation ${:.2} · expires {} UTC.",
                d.symbol,
                p.reference_entry_price,
                p.structural_invalidation,
                p.plan_expiration.format("%H:%M")
            ));
        }
        if let Some(e) = d.supporting_evidence.first() {
            facts.push(e.text.clone());
        }
        if let Some(e) = d.contradicting_evidence.first() {
            facts.push(format!("Against: {}", e.text));
        }
        if let Some(m) = d.missing_requirements.first() {
            facts.push(format!("Missing: {m}"));
        }
        if let Some(ts) = d.data_timestamp {
            facts.push(format!("Data {} UTC", ts.format("%F %H:%M")));
        }
        let mut seen_lifecycle: HashMap<String, String> = HashMap::new();
        for tr in &out.transitions {
            let key = format!("{}:{}", tr.signal_id, tr.to_state);
            if seen_lifecycle.contains_key(&key) {
                continue;
            }
            seen_lifecycle.insert(key, tr.to_state.clone());
            let ev_type = match tr.to_state.as_str() {
                s if s.contains("Invalidated") => "signal.invalidated",
                s if s.contains("Expired") => "signal.expired",
                _ if tr.from_state.is_none() => "signal.created",
                _ => "signal.updated",
            };
            self.publish(json!({
                "type": ev_type,
                "symbol": d.symbol, "data_state": quality.as_str(), "session": session,
                "signal_id": tr.signal_id,
                "from_state": tr.from_state,
                "to_state": tr.to_state,
                "note": tr.note,
            }));
        }
        for plan in &out.plans {
            self.publish(json!({
                "type": "trade_plan.created",
                "symbol": d.symbol, "data_state": quality.as_str(), "session": session,
                "plan_id": plan.plan_id,
                "signal_id": plan.signal_id,
            }));
        }
        self.publish(json!({
            "type": "decision.updated",
            "signal_id": d.selected_signal_id,
            "symbol": d.symbol, "data_state": quality.as_str(), "session": session,
            "live_options_ok": out.eligibility.live_options_ok,
            "strategy": plan.map(|p| &p.strategy_id),
            "note": facts.join(" · "),
            "directional_state": out.decision.directional_state,
            "market_regime": out.decision.market_regime,
            "selected_signal_id": out.decision.selected_signal_id,
            "setup_bar_minutes": out.setup_bar_minutes,
        }));
        self.publish(json!({
            "type": "risk.updated",
            "symbol": d.symbol, "data_state": quality.as_str(), "session": session,
            "live_options_ok": out.eligibility.live_options_ok,
            "reasons": out.eligibility.reasons,
        }));
        self.publish(json!({
            "type": "skill.status.changed",
            "skills_loaded": self.registry.len(),
            "pipeline": ["market_data", "scanner", "entry", "exit_plan", "risk"],
            "persistence_degraded": self.persistence_status(),
        }));
    }
}

pub type SharedResearch = Arc<ResearchEngine>;

fn quote_age_exchange_only(snap: &optiondesk_market_data::MarketSnapshot) -> Option<i64> {
    // Never substitute retrieval timestamp for missing exchange quote time (live eligibility).
    snap.quote
        .exchange_timestamp
        .or(snap.provenance.exchange_timestamp)
        .map(|t| (Utc::now() - t).num_seconds())
}

fn evaluate_from_cache(
    research: &ResearchEngine,
    cache: &optiondesk_market_data::MarketCache,
    symbol: &str,
    full_scan: bool,
) {
    let Some(snap) = cache.get(symbol, Timeframe::M5) else {
        return;
    };
    let m1 = cache.get(symbol, Timeframe::M1).map(|s| s.candles.candles);
    let quote_age = quote_age_exchange_only(&snap);
    if full_scan {
        let _ = research.on_setup_feed_update(
            symbol,
            &snap.candles.candles,
            m1,
            snap.provenance.state,
            snap.status.session,
            quote_age,
            None,
        );
    } else {
        let _ = research.lifecycle_heartbeat(
            symbol,
            &snap.candles.candles,
            m1,
            snap.provenance.state,
            snap.status.session,
            quote_age,
        );
    }
}

/// Spawn worker: market-driven candle eval + periodic lifecycle/risk heartbeat.
/// Lagged receivers resync from cache instead of terminating.
pub fn spawn_research_worker(
    research: SharedResearch,
    cache: Arc<optiondesk_market_data::MarketCache>,
    mut market_rx: broadcast::Receiver<optiondesk_market_data::MarketEvent>,
    symbol: String,
    forward_log: Arc<crate::forward_log::ForwardTestLog>,
) {
    research.worker_running.store(true, Ordering::SeqCst);
    tokio::spawn(async move {
        info!(
            "research worker started (canonical {}m + lifecycle heartbeat)",
            CANONICAL_SETUP_MINUTES
        );
        let mut heartbeat = tokio::time::interval(Duration::from_secs(30));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    evaluate_from_cache(&research, &cache, &symbol, false);
                    if let Some(out) = research.snapshot() {
                        forward_log.append(
                            "research.lifecycle_heartbeat",
                            json!({
                                "setup_bar": research.worker_health().last_setup_bar,
                                "directional": format!("{:?}", out.decision.directional_state),
                                "eligibility": out.decision.live_options_eligibility,
                                "hits": out.scan.hits.len(),
                            }),
                        );
                    }
                }
                recv = market_rx.recv() => {
                    match recv {
                        Ok(ev) => {
                            use optiondesk_market_data::MarketEvent;
                            match ev {
                                MarketEvent::Snapshot(snap) => {
                                    if snap.timeframe != Timeframe::M5.as_str() {
                                        continue;
                                    }
                                    let m1 = cache.get(&symbol, Timeframe::M1).map(|s| s.candles.candles);
                                    let quote_age = quote_age_exchange_only(&snap);
                                    let out = research.on_setup_feed_update(
                                        &symbol,
                                        &snap.candles.candles,
                                        m1,
                                        snap.provenance.state,
                                        snap.status.session,
                                        quote_age,
                                        None,
                                    );
                                    if let Some(out) = out.as_ref() {
                                        forward_log.append(
                                            "research.candle_eval",
                                            json!({
                                                "data_state": snap.provenance.state,
                                                "session": format!("{:?}", snap.status.session),
                                                "quote_age_exchange_only": quote_age,
                                                "price": snap.quote.price,
                                                "hits": out.scan.hits.len(),
                                                "directional": format!("{:?}", out.decision.directional_state),
                                                "eligibility": out.decision.live_options_eligibility,
                                                "live_recommendation": false,
                                            }),
                                        );
                                    }
                                }
                                MarketEvent::ProviderStatus { healthy, message, .. } => {
                                    info!(healthy, %message, "research worker saw provider status");
                                    forward_log.append(
                                        "provider.status",
                                        json!({ "healthy": healthy, "message": message }),
                                    );
                                    evaluate_from_cache(&research, &cache, &symbol, false);
                                }
                                _ => {}
                            }
                        }
                        Err(RecvError::Lagged(n)) => {
                            warn!(skipped = n, "research worker lagged — resync from cache");
                            research.lag_recoveries.fetch_add(1, Ordering::SeqCst);
                            forward_log.append(
                                "research.lag_resync",
                                json!({ "skipped": n }),
                            );
                            evaluate_from_cache(&research, &cache, &symbol, true);
                        }
                        Err(RecvError::Closed) => {
                            warn!("research market channel closed — stopping worker");
                            research.worker_running.store(false, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use optiondesk_core::Candle;

    #[test]
    fn same_bar_skips_duplicate_full_scan_marker() {
        let dir = tempfile::tempdir().unwrap();
        let skills = PathBuf::from("skills");
        if !skills.exists() {
            return; // skip if cwd wrong in unit isolation
        }
        let eng = ResearchEngine::new(skills, dir.path().join("t.db")).unwrap();
        let now = Utc::now().timestamp();
        let candles: Vec<Candle> = (0..40)
            .map(|i| Candle {
                time: now - (40 - i) * 300,
                open: 100.0,
                high: 101.0,
                low: 99.0,
                close: 100.5,
                volume: Some(1.0),
                incomplete: false,
            })
            .collect();
        let _ = eng.on_setup_feed_update(
            "SPY",
            &candles,
            None,
            DataState::Delayed,
            MarketSession::Closed,
            Some(10_000),
            None,
        );
        let bar = *eng.last_setup_bar.lock();
        let _ = eng.on_setup_feed_update(
            "SPY",
            &candles,
            None,
            DataState::Delayed,
            MarketSession::Closed,
            Some(10_000),
            None,
        );
        assert_eq!(*eng.last_setup_bar.lock(), bar);
        // Heartbeat still allowed
        let _ = eng.lifecycle_heartbeat(
            "SPY",
            &candles,
            None,
            DataState::Stale,
            MarketSession::Closed,
            Some(20_000),
        );
        assert!(eng.last_lifecycle_heartbeat_at.lock().is_some());
    }
}
