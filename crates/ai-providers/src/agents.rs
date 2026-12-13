use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use parking_lot::Mutex;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{info, warn};

use crate::registry::ProviderRegistry;
use crate::settings::{AnalysisMode, SharedAiSettings};
use crate::types::{AgentAnalysis, AgentTriggerFlags, AnalysisBundle, MarketContextPayload};
use crate::Result;

struct CacheEntry {
    bundle: AnalysisBundle,
    stored_at: Instant,
}

pub struct AgentOrchestrator {
    registry: Arc<ProviderRegistry>,
    settings: SharedAiSettings,
    semaphore: Arc<Semaphore>,
    cache: Mutex<HashMap<String, CacheEntry>>,
    /// Single-flight: keys currently in progress.
    in_flight: Mutex<HashMap<String, Instant>>,
    /// Circuit breaker: consecutive provider failures.
    consecutive_failures: Mutex<u32>,
}

impl AgentOrchestrator {
    pub fn new(registry: Arc<ProviderRegistry>, settings: SharedAiSettings) -> Self {
        let max = settings.get().max_concurrent_requests.max(1);
        Self {
            registry,
            settings,
            semaphore: Arc::new(Semaphore::new(max)),
            cache: Mutex::new(HashMap::new()),
            in_flight: Mutex::new(HashMap::new()),
            consecutive_failures: Mutex::new(0),
        }
    }

    pub fn settings(&self) -> &SharedAiSettings {
        &self.settings
    }

    pub fn registry(&self) -> Arc<ProviderRegistry> {
        self.registry.clone()
    }

    pub fn provider(&self) -> Arc<dyn crate::provider::AiProvider> {
        self.registry.active()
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
        if !t.technical
            && (context.rsi14.is_some()
                || context.ema9.is_some()
                || !context.signals.is_empty()
                || !context.technical_evidence.is_empty())
        {
            t.technical = true;
        }
        if !t.news && (!context.news_evidence.is_empty() || !context.news_headlines.is_empty()) {
            t.news = true;
        }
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
        if t.technical || t.news || t.macro_agent || t.risk {
            t.supervisor = true;
        }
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
                    format!("Deterministic technical summary: {}", nums.join("; "))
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
                    "No scheduled economic events in local calendar at analysis timestamp".into()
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
                    format!("Risk evidence: {}", context.risk_evidence.join("; "))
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
                "Deterministic fallback — generative provider unavailable or agent failed".into(),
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

    fn is_generative_success(a: &AgentAnalysis) -> bool {
        !a.status.contains("deterministic_fallback")
            && a.status != "failed"
            && a.status != "skipped_circuit_open"
            && a.status != "skipped_budget"
    }

    /// Role-specific multi-agent execution with selective triggers and analysis modes.
    pub async fn analyze(&self, context: MarketContextPayload) -> AnalysisBundle {
        self.analyze_with_mode(context, None).await
    }

    pub async fn analyze_with_mode(
        &self,
        context: MarketContextPayload,
        mode_override: Option<AnalysisMode>,
    ) -> AnalysisBundle {
        let cfg = self.settings.get();
        let mode = mode_override.unwrap_or_else(|| AnalysisMode::parse(&cfg.analysis_mode));

        if !cfg.enabled && mode != AnalysisMode::Offline {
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

        // Cloud opt-in gate for Gemini.
        if cfg.provider.eq_ignore_ascii_case("gemini")
            && !cfg.cloud_opt_in
            && mode != AnalysisMode::Offline
        {
            return AnalysisBundle {
                ok: false,
                model: cfg.model.clone(),
                provider: cfg.provider.clone(),
                latency_ms: 0,
                analyzed_at: Utc::now(),
                agents: vec![],
                decision: "BLOCKED".into(),
                error: Some(
                    "Gemini cloud analysis is opt-in. Enable cloud_opt_in in Settings before sending market evidence."
                        .into(),
                ),
            };
        }

        if mode == AnalysisMode::Offline || cfg.provider.eq_ignore_ascii_case("offline") {
            let started = Instant::now();
            let agents = vec![
                Self::deterministic_agent("technical", &context),
                Self::deterministic_agent("news", &context),
                Self::deterministic_agent("macro", &context),
                Self::deterministic_agent("risk", &context),
                Self::deterministic_agent("supervisor", &context),
            ];
            return AnalysisBundle {
                ok: false,
                model: "deterministic".into(),
                provider: "offline".into(),
                latency_ms: started.elapsed().as_millis() as u64,
                analyzed_at: Utc::now(),
                agents,
                decision: "BLOCKED".into(),
                error: Some("offline deterministic analysis (not generative AI)".into()),
            };
        }

        let triggers = Self::resolve_triggers(&context);
        let mut roles: Vec<&str> = Vec::new();
        match mode {
            AnalysisMode::Fast => {
                // Single combined request via technical role with compact multi-domain prompt.
                roles.push("technical");
            }
            AnalysisMode::Specialist => {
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
                if roles.is_empty() {
                    roles.push("technical");
                }
            }
            AnalysisMode::Deep => {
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
                if roles.is_empty() {
                    roles.push("technical");
                }
            }
            AnalysisMode::Offline => unreachable!(),
        }
        let run_supervisor = mode == AnalysisMode::Deep && triggers.supervisor;

        let active_model = if cfg.provider.eq_ignore_ascii_case("gemini") {
            cfg.gemini_model.clone()
        } else {
            cfg.model.clone()
        };

        let cache_key = {
            use sha2::{Digest, Sha256};
            let raw = format!(
                "provider={}|model={}|mode={}|temp={}|ctx={}|out={}|snap={}|roles={:?}|symbol={}|tf={}|price={:?}|state={}|signals={:?}|news_ids={:?}|econ={:?}|data_ts={:?}|completed={:?}",
                cfg.provider,
                active_model,
                mode.as_str(),
                cfg.temperature,
                cfg.context_window,
                cfg.max_output_tokens,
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
                context.completed_candle_timestamp,
            );
            hex::encode(Sha256::digest(raw.as_bytes()))
        };

        {
            let cache = self.cache.lock();
            if let Some(entry) = cache.get(&cache_key) {
                if entry.stored_at.elapsed() < Duration::from_secs(cfg.cache_ttl_seconds) {
                    let cached = entry.bundle.clone();
                    // Only serve generative successes from cache.
                    if cached.ok && cached.agents.iter().any(Self::is_generative_success) {
                        return cached;
                    }
                }
            }
        }

        {
            let mut flight = self.in_flight.lock();
            if let Some(started) = flight.get(&cache_key) {
                if started.elapsed() < Duration::from_secs(cfg.timeout_seconds.max(30)) {
                    return AnalysisBundle {
                        ok: false,
                        model: active_model,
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
                    model: active_model,
                    provider: cfg.provider,
                    latency_ms: 0,
                    analyzed_at: Utc::now(),
                    agents: vec![],
                    decision: "BLOCKED".into(),
                    error: Some("concurrency limit".into()),
                };
            }
        };

        // Refresh provider clients from latest settings before inference.
        if cfg.provider.eq_ignore_ascii_case("ollama") {
            self.registry.refresh_ollama();
        } else if cfg.provider.eq_ignore_ascii_case("gemini") {
            let _ = self.registry.refresh_gemini();
        }

        let provider = self.registry.active();
        let request_started_at = Instant::now();
        let started = Instant::now();
        let mut agents = Vec::new();
        let mut last_err = None;
        let mut circuit_open = *self.consecutive_failures.lock() >= 3;
        let global_budget =
            Duration::from_secs(cfg.analysis_budget_seconds.max(cfg.timeout_seconds));

        info!(
            ?roles,
            mode = mode.as_str(),
            model = %active_model,
            provider = %provider.name(),
            "running analysis"
        );

        for agent in &roles {
            let agent = *agent;
            if circuit_open {
                let mut det = Self::deterministic_agent(agent, &context);
                det.status = "skipped_circuit_open".into();
                agents.push(det);
                continue;
            }
            if request_started_at.elapsed() > global_budget {
                warn!(agent, "skipping agent — global analysis budget exceeded");
                let mut det = Self::deterministic_agent(agent, &context);
                det.status = "skipped_budget".into();
                agents.push(det);
                continue;
            }

            let mut role_ctx = context.clone();
            if mode == AnalysisMode::Fast {
                role_ctx.system_instructions = "You are OptionDesk fast analyst. Combine technical, news, macro and risk evidence into one JSON analysis. Use only supplied evidence. Never invent quotes, news, or probabilities. Live options recommendations stay BLOCKED.".into();
            } else {
                role_ctx.system_instructions = format!(
                    "You are the OptionDesk {agent} agent. Use only supplied evidence. Never invent quotes, news, or probabilities. Live options recommendations stay BLOCKED."
                );
            }

            let per_timeout = cfg.timeout_seconds.min(
                global_budget
                    .saturating_sub(request_started_at.elapsed())
                    .as_secs()
                    .max(5),
            );

            match provider
                .analyze_agent(
                    if mode == AnalysisMode::Fast {
                        "technical"
                    } else {
                        agent
                    },
                    &active_model,
                    &role_ctx,
                    cfg.temperature,
                    per_timeout,
                )
                .await
            {
                Ok((mut analysis, latency)) => {
                    *self.consecutive_failures.lock() = 0;
                    analysis.status =
                        if analysis.status.is_empty() || analysis.status == "completed" {
                            format!("completed:{latency}ms")
                        } else {
                            analysis.status
                        };
                    if mode == AnalysisMode::Fast {
                        analysis.agent = "fast".into();
                    }
                    agents.push(analysis);
                }
                Err(e) => {
                    warn!(agent, error = %e, "agent analysis failed");
                    last_err = Some(e.to_string());
                    let mut fails = self.consecutive_failures.lock();
                    *fails = fails.saturating_add(1);
                    // Trip circuit on timeout / auth / rate-limit — do not burn remaining budget.
                    let trip = e.to_string().contains("timeout")
                        || e.to_string().contains("authentication")
                        || e.to_string().contains("quota")
                        || e.to_string().contains("rate limit")
                        || *fails >= 2;
                    if trip {
                        circuit_open = true;
                        warn!(failures = *fails, "AI provider circuit opened");
                    }
                    agents.push(Self::deterministic_agent(agent, &context));
                }
            }
        }

        if run_supervisor && !circuit_open && request_started_at.elapsed() <= global_budget {
            let mut sup_ctx = context.clone();
            let specialist_summaries: Vec<String> = agents
                .iter()
                .map(|a| format!("{}: {}", a.agent, a.summary))
                .collect();
            sup_ctx.technical_evidence = specialist_summaries;
            let per_timeout = cfg.timeout_seconds.min(
                global_budget
                    .saturating_sub(request_started_at.elapsed())
                    .as_secs()
                    .max(5),
            );
            match provider
                .analyze_agent(
                    "supervisor",
                    &active_model,
                    &sup_ctx,
                    cfg.temperature,
                    per_timeout,
                )
                .await
            {
                Ok((analysis, _)) => {
                    *self.consecutive_failures.lock() = 0;
                    agents.push(analysis);
                }
                Err(e) => {
                    warn!(error = %e, "supervisor failed — deterministic fallback");
                    last_err = Some(e.to_string());
                    *self.consecutive_failures.lock() =
                        self.consecutive_failures.lock().saturating_add(1);
                    agents.push(Self::deterministic_agent("supervisor", &context));
                }
            }
        } else if run_supervisor {
            let mut det = Self::deterministic_agent("supervisor", &context);
            det.status = if circuit_open {
                "skipped_circuit_open".into()
            } else {
                "skipped_budget".into()
            };
            agents.push(det);
        }

        let generative_ok = agents.iter().any(Self::is_generative_success);
        let bundle = AnalysisBundle {
            ok: generative_ok,
            model: active_model,
            provider: cfg.provider.clone(),
            latency_ms: started.elapsed().as_millis() as u64,
            analyzed_at: Utc::now(),
            agents,
            decision: "BLOCKED".into(),
            error: if generative_ok {
                None
            } else {
                Some(last_err.unwrap_or_else(|| {
                    "analysis completed with deterministic fallback only (not generative AI)".into()
                }))
            },
        };

        self.in_flight.lock().remove(&cache_key);

        // Never cache failed / timeout / fallback-only results as successful AI analysis.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generative_success_excludes_fallback() {
        let a = AgentAnalysis {
            agent: "technical".into(),
            market_bias: "neutral".into(),
            evidence: vec![],
            contradictions: vec![],
            uncertainties: vec![],
            data_timestamp: None,
            summary: "x".into(),
            rejected_claims: vec![],
            supporting_evidence_ids: vec![],
            status: "deterministic_fallback".into(),
        };
        assert!(!AgentOrchestrator::is_generative_success(&a));
        let mut b = a.clone();
        b.status = "completed:120ms".into();
        assert!(AgentOrchestrator::is_generative_success(&b));
    }
}
