//! Research engine bridge: skill pipeline + SQLite + WS event dedupe.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use optiondesk_core::{Candle, DataState, MarketSession};
use optiondesk_skill_engine::{
    run_pipeline, PipelineOutput, PipelineParams, SignalStore, SkillRegistry,
};
use parking_lot::Mutex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tracing::{info, warn};

pub struct ResearchEngine {
    pub registry: SkillRegistry,
    pub store: SignalStore,
    last_events: Mutex<HashSet<String>>,
    last_output: Mutex<Option<PipelineOutput>>,
}

impl ResearchEngine {
    pub fn new(skills_dir: PathBuf, db_path: PathBuf) -> Result<Self, String> {
        let registry = match SkillRegistry::load_from_dir(&skills_dir) {
            Ok(r) => {
                info!(skills = r.len(), "skill registry loaded");
                r
            }
            Err(e) => {
                warn!(error = %e, "skill registry load failed — empty registry");
                SkillRegistry::default()
            }
        };
        let store = SignalStore::open(&db_path).map_err(|e| e.to_string())?;
        Ok(Self {
            registry,
            store,
            last_events: Mutex::new(HashSet::new()),
            last_output: Mutex::new(None),
        })
    }

    pub fn evaluate(
        &self,
        symbol: &str,
        candles: &[Candle],
        bar_minutes: u32,
        data_state: DataState,
        session: MarketSession,
        quote_age_secs: Option<i64>,
    ) -> PipelineOutput {
        let evaluation_clock = candles
            .last()
            .and_then(|c| {
                let end = c.time + (bar_minutes as i64) * 60;
                chrono::DateTime::from_timestamp(end, 0)
            })
            .unwrap_or_else(Utc::now);

        let out = run_pipeline(
            candles,
            &PipelineParams {
                symbol: symbol.into(),
                bar_minutes,
                evaluation_clock,
                data_state,
                session,
                quote_age_secs,
                options_quotes_verified: false,
                signal_max_age_secs: 6 * 3600,
            },
            Some(&self.store),
        );
        *self.last_output.lock() = Some(out.clone());
        out
    }

    /// Returns event payloads that have not been broadcast yet (deduped by content hash).
    pub fn drain_new_events(&self, out: &PipelineOutput) -> Vec<Value> {
        let mut events = Vec::new();
        for hit in &out.scan.hits {
            events.push(json!({
                "type": "signal.created",
                "signal_id": hit.signal_id,
                "strategy_id": hit.strategy_id,
                "direction": hit.direction,
                "lifecycle": hit.lifecycle,
            }));
            events.push(json!({
                "type": "signal.updated",
                "signal_id": hit.signal_id,
                "lifecycle": hit.lifecycle,
            }));
        }
        for plan in &out.plans {
            events.push(json!({
                "type": "trade_plan.created",
                "plan_id": plan.plan_id,
                "signal_id": plan.signal_id,
            }));
        }
        events.push(json!({
            "type": "decision.updated",
            "directional_state": out.decision.directional_state,
            "market_regime": out.decision.market_regime,
            "selected_signal_id": out.decision.selected_signal_id,
        }));
        events.push(json!({
            "type": "risk.updated",
            "live_options_ok": out.eligibility.live_options_ok,
            "reasons": out.eligibility.reasons,
        }));
        events.push(json!({
            "type": "skill.status.changed",
            "skills_loaded": self.registry.len(),
            "pipeline": ["market_data", "scanner", "entry", "exit_plan", "risk"],
        }));

        let mut out_events = Vec::new();
        let mut guard = self.last_events.lock();
        for payload in events {
            let bytes = serde_json::to_vec(&payload).unwrap_or_default();
            let hash = hex::encode(Sha256::digest(&bytes));
            if guard.insert(hash) {
                out_events.push(payload);
            }
        }
        if guard.len() > 5000 {
            guard.clear();
        }
        out_events
    }
}

pub type SharedResearch = Arc<ResearchEngine>;
