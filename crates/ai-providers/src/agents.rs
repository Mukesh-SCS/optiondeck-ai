use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use parking_lot::Mutex;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{info, warn};

use crate::provider::AiProvider;
use crate::settings::SharedAiSettings;
use crate::types::{AgentAnalysis, AgentTriggerFlags, AnalysisBundle, MarketContextPayload};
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
    /// Single-flight: keys currently in progress.
    in_flight: Mutex<HashMap<String, Instant>>,
}

impl AgentOrchestrator {
    pub fn new(provider: Arc<dyn AiProvider>, settings: SharedAiSettings) -> Self {
        let max = settings.get().max_concurrent_requests.max(1);
        Self {
            provider,
            settings,
            semaphore: Arc::new(Semaphore::new(max)),
            cache: Mutex::new(HashMap::new()),
            in_flight: Mutex::new(HashMap::new()),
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

    fn resolve_triggers(context: &MarketContextPayload) -> AgentTriggerFlags {
        let mut t = context.triggers.clone();
        // Meaningful setup / indicators → technical
        if !t.technical
            && (context.rsi14.is_some()
                || context.ema9.is_some()
                || !context.signals.is_empty()
                || !context.technical_evidence.is_empty())
        {
            t.technical = true;
        }
        // New relevant headlines available
        if !t.news && (!context.news_evidence.is_empty() || !context.news_headlines.is_empty()) {
            t.news = true;
        }
        // Always allow news agent to state empty-feed caveat when analyze is requested
        if !t.news && !context.news_feed_note.is_empty() {
            t.news = true;
        }
        if !t.macro_agent && !context.economic_evidence.is_empty() {
            t.macro_agent = true;
        }
        if !t.risk
            && (!context.risk_evidence.is_empty()
                || context.data_state == "STALE"
                || context.data_state == "UNAVAILABLE")
        {
            t.risk = true;
        }
        // Supervisor when any specialist is scheduled
        if t.technical || t.news || t.macro_agent || t.risk {
            t.supervisor = true;
        }
        // Ensure at least technical for explicit analyze calls with market context
        if !t.technical && !t.news && !t.macro_agent && !t.risk {
            t.technical = true;
            t.supervisor = true;
        }
        t
    }

    fn deterministic_agent(agent: &str, context: &MarketContextPayload) -> AgentAnalysis {
        let summary = match agent {
            "technical" => {
                let nums: Vec<_> = context
                    .numerical_evidence
                    .iter()
                    .map(|e| e.statement.as_str())
                    .collect();
                if nums.is_empty() {
                    format!(
                        "Deterministic technical summary for {}: regime={:?} signals={:?} (AI unavailable)",
                        context.symbol, context.regime, context.signals
                    )
                } else {
                    format!(
                        "Deterministic technical summary: {}",
                        nums.join("; ")
                    )
                }
            }
            "news" => {
                if context.news_evidence.is_empty() {
                    context.news_feed_note.clone().if_empty(
                        "No validated news items in SQLite at analysis timestamp — not proof that no important events occurred",
                    )
                } else {
                    format!(
                        "Validated news evidence ({} items): {}",
                        context.news_evidence.len(),
                        context
                            .news_evidence
                            .iter()
                            .take(5)
                            .map(|n| format!("[{}] {}", n.publisher, n.headline))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    )
                }
            }
            "macro" => {
                if context.economic_evidence.is_empty() {
                    "No scheduled economic events in local calendar at analysis timestamp"
                        .into()
                } else {
                    format!(
                        "Economic calendar evidence: {}",
                        context
                            .economic_evidence
                            .iter()
                            .take(5)
                            .map(|e| format!(
                                "{} @ {} ({})",
                                e.name, e.scheduled_at, e.release_status
                            ))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    )
                }
            }
            "risk" => {
                if context.risk_evidence.is_empty() {
                    format!(
                        "Risk context: data_state={} session={} — live options remain BLOCKED",
                        context.data_state, context.market_session
                    )
                } else {
                    format!(
                        "Risk evidence: {}",
                        context.risk_evidence.join("; ")
                    )
                }
            }
            _ => format!(
                "Supervisor deterministic merge: specialists reported on {} with decision BLOCKED (no live recommendations)",
                context.symbol
            ),
        };
        AgentAnalysis {
            agent: agent.into(),
            market_bias: "uncertain".into(),
            evidence: context
                .numerical_evidence
                .iter()
                .map(|e| e.statement.clone())
                .collect(),
            contradictions: context.contradicting_facts.clone(),
            uncertainties: vec![
                "Deterministic fallback — Ollama unavailable or agent failed".into(),
            ],
            data_timestamp: context.data_timestamp,
            summary,
            rejected_claims: vec![],
            supporting_evidence_ids: context
                .numerical_evidence
                .iter()
                .map(|e| e.evidence_id.clone())
                .collect(),
            status: "deterministic_fallback".into(),
        }
    }

    /// Role-specific multi-agent execution with selective triggers.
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

        let triggers = Self::resolve_triggers(&context);
        let mut roles: Vec<&str> = Vec::new();
        if triggers.technical {
            roles.push("technical");
        }
        if triggers.news {
            roles.push("news");
        }
        if triggers.macro_agent {
            roles.push("macro");
        }
        if triggers.risk {
            roles.push("risk");
        }
        // Supervisor last after specialists
        let run_supervisor = triggers.supervisor;

        let cache_key = {
            use sha2::{Digest, Sha256};
            let raw = format!(
                "provider={}|model={}|temp={}|snap={}|roles={:?}|symbol={}|tf={}|price={:?}|state={}|signals={:?}|news_ids={:?}|econ={:?}|data_ts={:?}",
                cfg.provider,
                cfg.model,
                cfg.temperature,
                context.evidence_snapshot_id,
                roles,
                context.symbol,
                context.timeframe,
                context.price,
                context.data_state,
                context.signals,
                context
                    .news_evidence
                    .iter()
                    .map(|n| n.news_id.as_str())
                    .collect::<Vec<_>>(),
                context
                    .economic_evidence
                    .iter()
                    .map(|e| e.event_id.as_str())
                    .collect::<Vec<_>>(),
                context.data_timestamp,
            );
            hex::encode(Sha256::digest(raw.as_bytes()))
        };

        {
            let cache = self.cache.lock();
            if let Some(entry) = cache.get(&cache_key) {
                if entry.stored_at.elapsed() < Duration::from_secs(cfg.cache_ttl_seconds) {
                    return entry.bundle.clone();
                }
            }
        }

        // Single-flight: reject duplicate concurrent identical requests
        {
            let mut flight = self.in_flight.lock();
            if let Some(started) = flight.get(&cache_key) {
                if started.elapsed() < Duration::from_secs(cfg.timeout_seconds.max(30)) {
                    return AnalysisBundle {
                        ok: false,
                        model: cfg.model.clone(),
                        provider: cfg.provider.clone(),
                        latency_ms: 0,
                        analyzed_at: Utc::now(),
                        agents: vec![],
                        decision: "BLOCKED".into(),
                        error: Some(
                            "single-flight: identical analysis already in progress — obsolete duplicate rejected"
                                .into(),
                        ),
                    };
                }
            }
            flight.insert(cache_key.clone(), Instant::now());
        }

        let _permit = match self.acquire().await {
            Ok(p) => p,
            Err(_) => {
                self.in_flight.lock().remove(&cache_key);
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

        let request_started_at = Instant::now();
        let started = Instant::now();
        let mut agents = Vec::new();
        let mut last_err = None;
        let role_budget = Duration::from_secs(
            cfg.timeout_seconds
                .saturating_mul((roles.len() as u64).max(1) + 1),
        );

        info!(?roles, model = %cfg.model, "running specialist agents");

        for agent in &roles {
            let agent = *agent;
            let mut role_ctx = context.clone();
            role_ctx.system_instructions = format!(
                "You are the OptionDesk {agent} agent. Use only supplied evidence. Never invent quotes, news, or probabilities. Live options recommendations stay BLOCKED."
            );
            if request_started_at.elapsed() > role_budget {
                warn!(agent, "skipping agent — request budget exceeded");
                agents.push(Self::deterministic_agent(agent, &context));
                continue;
            }
            match self
                .provider
                .analyze_agent(
                    agent,
                    &cfg.model,
                    &role_ctx,
                    cfg.temperature,
                    cfg.timeout_seconds,
                )
                .await
            {
                Ok((mut analysis, latency)) => {
                    analysis.status = if analysis.status.is_empty() {
                        format!("completed:{latency}ms")
                    } else {
                        analysis.status
                    };
                    agents.push(analysis);
                }
                Err(e) => {
                    warn!(agent, error = %e, "agent analysis failed — deterministic fallback");
                    last_err = Some(e.to_string());
                    agents.push(Self::deterministic_agent(agent, &context));
                }
            }
        }

        if run_supervisor {
            let mut sup_ctx = context.clone();
            let specialist_summaries: Vec<String> = agents
                .iter()
                .map(|a| format!("{}: {}", a.agent, a.summary))
                .collect();
            sup_ctx.technical_evidence = specialist_summaries;
            match self
                .provider
                .analyze_agent(
                    "supervisor",
                    &cfg.model,
                    &sup_ctx,
                    cfg.temperature,
                    cfg.timeout_seconds,
                )
                .await
            {
                Ok((analysis, _)) => agents.push(analysis),
                Err(e) => {
                    warn!(error = %e, "supervisor failed — deterministic fallback");
                    last_err = Some(e.to_string());
                    agents.push(Self::deterministic_agent("supervisor", &context));
                }
            }
        }

        let bundle = AnalysisBundle {
            ok: agents.iter().any(|a| a.status != "failed"),
            model: cfg.model.clone(),
            provider: cfg.provider.clone(),
            latency_ms: started.elapsed().as_millis() as u64,
            analyzed_at: Utc::now(),
            agents,
            decision: "BLOCKED".into(),
            error: last_err,
        };

        self.in_flight.lock().remove(&cache_key);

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

trait IfEmpty {
    fn if_empty(self, fallback: &str) -> String;
}

impl IfEmpty for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.trim().is_empty() {
            fallback.into()
        } else {
            self
        }
    }
}
