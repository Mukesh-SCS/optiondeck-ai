//! Central research worker: one evaluation per market update; GET is read-only.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use chrono::Utc;
use optiondesk_core::{Candle, DataState, MarketSession, Timeframe};
use optiondesk_skill_engine::{
    run_pipeline, EvaluationClocks, PipelineOutput, PipelineParams, SignalStore, SkillRegistry,
    CANONICAL_SETUP_MINUTES,
};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct ResearchEvent {
    pub seq: u64,
    pub payload: Value,
}

pub struct ResearchEngine {
    pub registry: SkillRegistry,
    pub store: SignalStore,
    last_output: Mutex<Option<PipelineOutput>>,
    event_log: Mutex<VecDeque<ResearchEvent>>,
    seq: AtomicU64,
    tx: broadcast::Sender<ResearchEvent>,
    /// Last finalized setup bar open time evaluated (dedupe identical updates).
    last_setup_bar: Mutex<Option<i64>>,
    persistence_degraded: Mutex<Option<String>>,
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

    pub fn events_since(&self, after_seq: u64) -> Vec<ResearchEvent> {
        self.event_log
            .lock()
            .iter()
            .filter(|e| e.seq > after_seq)
            .cloned()
            .collect()
    }

    /// Evaluate using canonical 5m setup candles. Chart TF must not be passed as bar_minutes.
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

    /// Process a strategy market update once. Skips if same completed setup bar already handled.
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

        // Dedupe on last completed setup bar open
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
                // Identical finalized bar — still allow reconcile? Skip full rescan publish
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
        self.publish_from_output(&out);
        Some(out)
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

    pub fn publish_from_output(&self, out: &PipelineOutput) {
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
                "signal_id": tr.signal_id,
                "from_state": tr.from_state,
                "to_state": tr.to_state,
                "note": tr.note,
            }));
        }
        for plan in &out.plans {
            self.publish(json!({
                "type": "trade_plan.created",
                "plan_id": plan.plan_id,
                "signal_id": plan.signal_id,
            }));
        }
        self.publish(json!({
            "type": "decision.updated",
            "directional_state": out.decision.directional_state,
            "market_regime": out.decision.market_regime,
            "selected_signal_id": out.decision.selected_signal_id,
            "setup_bar_minutes": out.setup_bar_minutes,
        }));
        self.publish(json!({
            "type": "risk.updated",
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

/// Spawn worker: listen to market events, evaluate strategy feed once, broadcast research.
pub fn spawn_research_worker(
    research: SharedResearch,
    cache: Arc<optiondesk_market_data::MarketCache>,
    mut market_rx: broadcast::Receiver<optiondesk_market_data::MarketEvent>,
    symbol: String,
) {
    tokio::spawn(async move {
        info!(
            "research worker started (canonical {}m)",
            CANONICAL_SETUP_MINUTES
        );
        while let Ok(ev) = market_rx.recv().await {
            use optiondesk_market_data::MarketEvent;
            let MarketEvent::Snapshot(snap) = ev else {
                continue;
            };
            // Only drive strategy from M5 cache entries
            if snap.timeframe != Timeframe::M5.as_str() {
                continue;
            }
            let m1 = cache.get(&symbol, Timeframe::M1).map(|s| s.candles.candles);
            let quote_age = snap
                .quote
                .exchange_timestamp
                .or(Some(snap.provenance.retrieved_at))
                .map(|t| (Utc::now() - t).num_seconds());
            let _ = research.on_setup_feed_update(
                &symbol,
                &snap.candles.candles,
                m1,
                snap.provenance.state,
                snap.status.session,
                quote_age,
                None,
            );
        }
    });
}
