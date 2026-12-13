use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use parking_lot::Mutex;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::warn;

use crate::provider::AiProvider;
use crate::settings::SharedAiSettings;
use crate::types::{AnalysisBundle, MarketContextPayload};
use crate::Result;

struct CacheEntry {
    bundle: AnalysisBundle,
    stored_at: Instant,
}

pub struct AgentOrchestrator {
    provider: Arc<dyn AiProvider>,
    settings: SharedAiSettings,
    semaphore: Arc<Semaphore>,
    cache: Mutex<HashMap<String, CacheEntry>>,
}

impl AgentOrchestrator {
    pub fn new(provider: Arc<dyn AiProvider>, settings: SharedAiSettings) -> Self {
        let max = settings.get().max_concurrent_requests.max(1);
        Self {
            provider,
            settings,
            semaphore: Arc::new(Semaphore::new(max)),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn settings(&self) -> &SharedAiSettings {
        &self.settings
    }

    pub fn provider(&self) -> Arc<dyn AiProvider> {
        self.provider.clone()
    }

    async fn acquire(&self) -> Result<OwnedSemaphorePermit> {
        Ok(self
            .semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("semaphore"))
    }

    /// Run a selective analysis (technical + supervisor) against validated market context.
    pub async fn analyze(&self, context: MarketContextPayload) -> AnalysisBundle {
        let cfg = self.settings.get();
        if !cfg.enabled {
            return AnalysisBundle {
                ok: false,
                model: cfg.model,
                provider: cfg.provider,
                latency_ms: 0,
                analyzed_at: Utc::now(),
                agents: vec![],
                decision: "BLOCKED".into(),
                error: Some("AI disabled in settings".into()),
            };
        }

        // Deterministic context hash — model/skill/decision changes must miss cache
        let cache_key = {
            use sha2::{Digest, Sha256};
            let raw = format!(
                "provider={}|model={}|temp={}|ttl={}|role=technical|symbol={}|tf={}|price={:?}|state={}|session={}|ema9={:?}|ema21={:?}|rsi={:?}|vwap={:?}|regime={:?}|signals={:?}|news={:?}|data_ts={:?}|warnings={:?}",
                cfg.provider,
                cfg.model,
                cfg.temperature,
                cfg.cache_ttl_seconds,
                context.symbol,
                context.timeframe,
                context.price,
                context.data_state,
                context.market_session,
                context.ema9,
                context.ema21,
                context.rsi14,
                context.vwap,
                context.regime,
                context.signals,
                context.news_headlines,
                context.data_timestamp,
                context.provenance_warnings,
            );
            hex::encode(Sha256::digest(raw.as_bytes()))
        };
        {
            let cache = self.cache.lock();
            if let Some(entry) = cache.get(&cache_key) {
                if entry.stored_at.elapsed() < Duration::from_secs(cfg.cache_ttl_seconds) {
                    let mut b = entry.bundle.clone();
                    // mark conceptually cached via error field unused — keep as-is
                    let _ = &mut b;
                    return entry.bundle.clone();
                }
            }
        }

        let _permit = match self.acquire().await {
            Ok(p) => p,
            Err(_) => {
                return AnalysisBundle {
                    ok: false,
                    model: cfg.model,
                    provider: cfg.provider,
                    latency_ms: 0,
                    analyzed_at: Utc::now(),
                    agents: vec![],
                    decision: "BLOCKED".into(),
                    error: Some("concurrency limit".into()),
                };
            }
        };

        let started = Instant::now();
        // Selective: one shared model, one specialist pass unless user opts into more later.
        // Avoid firing every agent on every request (keeps chart/engine independent & responsive).
        let agents_to_run = ["technical"];
        let mut agents = Vec::new();
        let mut last_err = None;

        for agent in agents_to_run {
            match self
                .provider
                .analyze_agent(
                    agent,
                    &cfg.model,
                    &context,
                    cfg.temperature,
                    cfg.timeout_seconds,
                )
                .await
            {
                Ok((analysis, _)) => agents.push(analysis),
                Err(e) => {
                    warn!(agent, error = %e, "agent analysis failed");
                    last_err = Some(e.to_string());
                }
            }
        }

        let bundle = AnalysisBundle {
            ok: !agents.is_empty(),
            model: cfg.model.clone(),
            provider: cfg.provider.clone(),
            latency_ms: started.elapsed().as_millis() as u64,
            analyzed_at: Utc::now(),
            agents,
            decision: "BLOCKED".into(), // never live-recommend without verified options
            error: if last_err.is_some()
                && last_err.as_ref().map(|e| !e.is_empty()).unwrap_or(false)
            {
                last_err
            } else {
                None
            },
        };

        if bundle.ok {
            self.cache.lock().insert(
                cache_key,
                CacheEntry {
                    bundle: bundle.clone(),
                    stored_at: Instant::now(),
                },
            );
        }
        bundle
    }
}
