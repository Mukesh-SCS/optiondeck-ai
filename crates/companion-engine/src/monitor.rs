use chrono::Utc;

use crate::alerts::{AlertSeverity, CompanionAlert};
use crate::events::{ObservedMarketHealth, ObservedResearchEvent};
use crate::policies::physical_for_intel;
use crate::state::{MarketIntelState, PhysicalAnimState};
use crate::CompanionEngine;

/// Pure helpers + engine side-effects for mapping backend events → Dash state/alerts.
pub struct CompanionMonitor;

impl CompanionMonitor {
    pub fn on_research(engine: &CompanionEngine, ev: &ObservedResearchEvent) {
        let settings = engine.settings().get();
        if !settings.enabled || !settings.automatic_monitoring {
            return;
        }

        let reduced = settings.reduced_motion;
        if ev.event_type == "decision.updated"
            && (matches!(
                ev.data_state.as_deref(),
                Some("HISTORICAL" | "SIMULATED" | "STALE" | "UNAVAILABLE")
            ) || matches!(
                ev.session.as_deref(),
                Some("AFTER_HOURS" | "UNKNOWN" | "CLOSED" | "WEEKEND" | "HOLIDAY")
            ) || (ev.session.as_deref() == Some("PRE_MARKET")
                && !settings.premarket_monitoring))
        {
            return;
        }
        let data_quality = ev.data_state.clone().unwrap_or_else(|| "unknown".into());
        let live_ok = ev.live_options_ok.unwrap_or(false);
        let symbol = if ev.symbol.is_empty() {
            "SPY".into()
        } else {
            ev.symbol.clone()
        };
        let strategy = ev
            .strategy
            .clone()
            .unwrap_or_else(|| "trader-scanner".into());

        // Session / closed market
        if let Some(session) = &ev.session {
            let closed = session.eq_ignore_ascii_case("closed")
                || session.eq_ignore_ascii_case("weekend")
                || session.eq_ignore_ascii_case("holiday");
            if closed && settings.sleep_when_market_closes {
                engine.apply_status(|s| {
                    s.market_intel = MarketIntelState::MarketClosed;
                    s.physical = physical_for_intel(MarketIntelState::MarketClosed, reduced);
                    s.bubble = Some("Market closed — Dash is resting.".into());
                    s.data_quality = data_quality.clone();
                    s.last_event_at = Some(Utc::now());
                });
                return;
            }
        }

        match ev.event_type.as_str() {
            "signal.invalidated" => {
                let intel = MarketIntelState::InvalidationWarning;
                let sid = ev.signal_id.clone();
                engine.apply_status(|s| {
                    s.market_intel = intel;
                    s.physical = physical_for_intel(intel, reduced);
                    s.last_signal_id = sid.clone();
                    s.bubble = Some(format!(
                        "{symbol} research setup invalidated. Review the plan."
                    ));
                    s.data_quality = data_quality.clone();
                    s.last_event_at = Some(Utc::now());
                });
                let alert = CompanionAlert::new(
                    "invalidation",
                    format!("{symbol} setup invalidated"),
                    ev.note
                        .clone()
                        .unwrap_or_else(|| "Signal invalidated by deterministic rules.".into()),
                    AlertSeverity::Warning,
                    &symbol,
                    &strategy,
                    sid,
                    "INVALIDATED",
                    vec![ev
                        .note
                        .clone()
                        .unwrap_or_else(|| "Lifecycle transition to Invalidated".into())],
                    Some("Setup no longer valid under current evidence.".into()),
                    &data_quality,
                    live_ok,
                    format!(
                        "Deterministic invalidation for {}. No brokerage action taken.",
                        symbol
                    ),
                );
                engine.emit_alert(alert);
            }
            "signal.expired" => {
                let intel = MarketIntelState::WaitingForConfirmation;
                engine.apply_status(|s| {
                    s.market_intel = intel;
                    s.physical = physical_for_intel(intel, reduced);
                    s.last_signal_id = ev.signal_id.clone();
                    s.bubble = Some(format!("{symbol} research setup expired."));
                    s.data_quality = data_quality.clone();
                    s.last_event_at = Some(Utc::now());
                });
                let alert = CompanionAlert::new(
                    "exit",
                    format!("{symbol} setup expired"),
                    "Signal expired without confirmed entry conditions.".to_string(),
                    AlertSeverity::Info,
                    &symbol,
                    &strategy,
                    ev.signal_id.clone(),
                    "EXPIRED",
                    vec!["Lifecycle transition to Expired".into()],
                    None,
                    &data_quality,
                    live_ok,
                    "Expired signals do not produce entry alerts.".to_string(),
                );
                engine.emit_alert(alert);
            }
            "signal.created" | "signal.updated" => {
                Self::apply_directional(
                    engine,
                    ev,
                    &symbol,
                    &strategy,
                    &data_quality,
                    live_ok,
                    reduced,
                );
            }
            "decision.updated" => {
                Self::apply_directional(
                    engine,
                    ev,
                    &symbol,
                    &strategy,
                    &data_quality,
                    live_ok,
                    reduced,
                );
            }
            "risk.updated" => {
                if ev.live_options_ok == Some(false) {
                    let intel = MarketIntelState::RiskBlocked;
                    let reasons = if ev.risk_reasons.is_empty() {
                        vec!["Live options eligibility failed".into()]
                    } else {
                        ev.risk_reasons.clone()
                    };
                    engine.apply_status(|s| {
                        s.market_intel = intel;
                        s.physical = physical_for_intel(intel, reduced);
                        s.bubble = Some("Live trading blocked by risk guardian.".into());
                        s.data_quality = data_quality.clone();
                        s.last_event_at = Some(Utc::now());
                    });
                    let alert = CompanionAlert::new(
                        "risk",
                        "Risk guardian blocked live options".into(),
                        reasons.join("; "),
                        AlertSeverity::Critical,
                        &symbol,
                        &strategy,
                        ev.signal_id.clone(),
                        "RISK_BLOCKED",
                        reasons.clone(),
                        None,
                        &data_quality,
                        false,
                        "AI cannot override deterministic risk restrictions. Research-only.".into(),
                    );
                    engine.emit_alert(alert);
                }
            }
            "trade_plan.created" => {
                let intel = MarketIntelState::ConfirmedResearch;
                engine.apply_status(|s| {
                    s.market_intel = intel;
                    s.physical = physical_for_intel(intel, reduced);
                    s.last_signal_id = ev.signal_id.clone();
                    s.bubble = Some(format!(
                        "{symbol} research plan ready — review evidence before any action."
                    ));
                    s.data_quality = data_quality.clone();
                    s.last_event_at = Some(Utc::now());
                });
            }
            _ => {}
        }
    }

    fn apply_directional(
        engine: &CompanionEngine,
        ev: &ObservedResearchEvent,
        symbol: &str,
        strategy: &str,
        data_quality: &str,
        live_ok: bool,
        reduced: bool,
    ) {
        let dir = ev
            .directional_state
            .as_deref()
            .or(ev.to_state.as_deref())
            .unwrap_or("");
        let upper = dir.to_ascii_uppercase();

        let (intel, category, title, body, research_state) = if upper.contains("WATCH_CALL")
            || upper.contains("WATCHCALL")
            || upper.contains("BULLISH")
        {
            (
                MarketIntelState::WatchCall,
                "call_research",
                format!("{symbol} · CALL watch"),
                "Bullish research setup developing. Review evidence — not a brokerage order."
                    .into(),
                "WATCH_CALL",
            )
        } else if upper.contains("WATCH_PUT")
            || upper.contains("WATCHPUT")
            || upper.contains("BEARISH")
        {
            (
                MarketIntelState::WatchPut,
                "put_research",
                format!("{symbol} · PUT watch"),
                "Bearish research setup developing. Review evidence — not a brokerage order."
                    .into(),
                "WATCH_PUT",
            )
        } else if upper.contains("CONFIRMED") && (upper.contains("PUT") || upper.contains("CALL")) {
            (
                MarketIntelState::ConfirmedResearch,
                if upper.contains("BEAR") || upper.contains("PUT") {
                    "put_research"
                } else {
                    "call_research"
                },
                format!("{symbol} research setup confirmed"),
                format!(
                    "{symbol} research setup confirmed. Review the evidence and underlying research plan."
                ),
                "CONFIRMED_RESEARCH",
            )
        } else if upper.contains("BLOCK") {
            (
                MarketIntelState::RiskBlocked,
                "risk",
                format!("{symbol} research blocked"),
                "Directional state blocked by risk or missing confirmation.".into(),
                "BLOCKED",
            )
        } else if upper.contains("WAIT") {
            (
                MarketIntelState::WaitingForConfirmation,
                "call_research",
                format!("{symbol} waiting for confirmation"),
                "No active CALL/PUT confirmation yet.".into(),
                "WAITING",
            )
        } else {
            (
                MarketIntelState::MarketMonitoring,
                "call_research",
                format!("{symbol} monitoring"),
                "Dash is monitoring the canonical strategy feed.".into(),
                "MONITORING",
            )
        };

        // Do not alert on generic monitoring / wait with no signal
        let should_alert = matches!(
            intel,
            MarketIntelState::ConfirmedResearch | MarketIntelState::RiskBlocked
        ) || (matches!(
            intel,
            MarketIntelState::WatchCall | MarketIntelState::WatchPut
        ) && ev.signal_id.is_some());

        // Never invent contract recommendations without live eligibility
        let mut body = body;
        if matches!(
            intel,
            MarketIntelState::WatchCall | MarketIntelState::WatchPut
        ) {
            if let Some(note) = ev.note.as_ref().filter(|s| !s.is_empty()) {
                body = note.clone();
            }
        }
        if !live_ok
            && matches!(
                intel,
                MarketIntelState::WatchCall
                    | MarketIntelState::WatchPut
                    | MarketIntelState::ConfirmedResearch
            )
        {
            body.push_str(" Live options blocked.");
        }

        engine.apply_status(|s| {
            s.market_intel = intel;
            s.physical = physical_for_intel(intel, reduced);
            s.last_signal_id = ev.signal_id.clone();
            s.bubble = Some(title.clone());
            s.data_quality = data_quality.to_string();
            s.last_event_at = Some(Utc::now());
        });

        if should_alert {
            let evidence = {
                let mut e = Vec::new();
                if let Some(n) = &ev.note {
                    e.push(n.clone());
                }
                if let Some(r) = &ev.market_regime {
                    e.push(format!("regime={r}"));
                }
                if e.is_empty() {
                    e.push(format!("directional_state={dir}"));
                }
                e
            };
            let severity = if intel == MarketIntelState::RiskBlocked {
                AlertSeverity::Critical
            } else if intel == MarketIntelState::ConfirmedResearch {
                AlertSeverity::Warning
            } else {
                AlertSeverity::Info
            };
            let alert = CompanionAlert::new(
                category,
                title,
                body,
                severity,
                symbol,
                strategy,
                ev.signal_id.clone(),
                research_state,
                evidence,
                Some("Invalidation follows scanner/entry lifecycle rules.".into()),
                data_quality,
                live_ok,
                format!(
                    "Level-1 explanation from Rust events only. live_options_eligible={live_ok}."
                ),
            );
            engine.emit_alert(alert);
        }
    }

    pub fn on_market_health(engine: &CompanionEngine, health: &ObservedMarketHealth) {
        let settings = engine.settings().get();
        if !settings.enabled {
            return;
        }
        let reduced = settings.reduced_motion;
        let ds = health.data_state.to_ascii_uppercase();

        if !health.provider_healthy {
            let intel = MarketIntelState::ProviderOffline;
            engine.apply_status(|s| {
                s.market_intel = intel;
                s.physical = physical_for_intel(intel, reduced);
                s.provider_label = "offline".into();
                s.data_quality = health.data_state.clone();
                s.bubble = Some("Market data provider offline.".into());
                s.last_event_at = Some(Utc::now());
            });
            let alert = CompanionAlert::new(
                "provider",
                "Provider offline".into(),
                format!("{} feed unhealthy", health.symbol),
                AlertSeverity::Critical,
                &health.symbol,
                "market-data",
                None,
                "PROVIDER_OFFLINE",
                vec![format!("data_state={}", health.data_state)],
                None,
                &health.data_state,
                false,
                "Dash continues with last known deterministic state; no invented quotes.".into(),
            );
            engine.emit_alert(alert);
            return;
        }

        if ds.contains("STALE") || ds.contains("UNAVAILABLE") {
            let intel = MarketIntelState::DataStale;
            engine.apply_status(|s| {
                s.market_intel = intel;
                s.physical = physical_for_intel(intel, reduced);
                s.provider_label = "degraded".into();
                s.data_quality = health.data_state.clone();
                s.bubble = Some("Market data stale or unavailable.".into());
                s.last_event_at = Some(Utc::now());
            });
            let alert = CompanionAlert::new(
                "data_quality",
                "Data quality warning".into(),
                format!("{} data_state={}", health.symbol, health.data_state),
                AlertSeverity::Warning,
                &health.symbol,
                "market-data",
                None,
                "DATA_STALE",
                vec![format!("data_state={}", health.data_state)],
                None,
                &health.data_state,
                false,
                "Stale data cannot justify live contract recommendations.".into(),
            );
            engine.emit_alert(alert);
            return;
        }

        let closed = health.session.eq_ignore_ascii_case("closed")
            || health.session.eq_ignore_ascii_case("weekend");
        if closed && settings.sleep_when_market_closes {
            let intel = MarketIntelState::MarketClosed;
            engine.apply_status(|s| {
                s.market_intel = intel;
                s.physical = PhysicalAnimState::Sleeping;
                s.provider_label = "ok".into();
                s.data_quality = health.data_state.clone();
                s.bubble = Some("Session closed — resting.".into());
                s.last_event_at = Some(Utc::now());
            });
            return;
        }

        engine.apply_status(|s| {
            if matches!(
                s.market_intel,
                MarketIntelState::ProviderOffline
                    | MarketIntelState::DataStale
                    | MarketIntelState::MarketClosed
                    | MarketIntelState::Sleeping
            ) {
                s.market_intel = MarketIntelState::MarketMonitoring;
                s.physical = physical_for_intel(MarketIntelState::MarketMonitoring, reduced);
                s.bubble = Some("Monitoring canonical 5m feed.".into());
            }
            s.provider_label = "ok".into();
            s.data_quality = health.data_state.clone();
            s.last_event_at = Some(Utc::now());
        });
    }

    /// Level-1 chat answers without LLM — grounded in snapshot fields only.
    pub fn deterministic_chat(snapshot_json: &serde_json::Value, question: &str) -> String {
        let q = question.to_ascii_lowercase();
        let intel = snapshot_json
            .get("market_intel")
            .and_then(|v| v.as_str())
            .unwrap_or("MARKET_MONITORING");
        let bubble = snapshot_json
            .get("bubble")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let quality = snapshot_json
            .get("data_quality")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let signal = snapshot_json
            .get("last_signal_id")
            .and_then(|v| v.as_str())
            .unwrap_or("none");

        let alerts = snapshot_json.get("alerts").and_then(|a| a.as_array());
        let latest = |categories: &[&str]| {
            let a = alerts?
                .iter()
                .find(|a| categories.contains(&a["category"].as_str().unwrap_or("")))?;
            Some(format!(
                "{} · {} · {}. {}",
                a["trigger_timestamp"].as_str()?,
                a["data_quality"].as_str()?,
                a["title"].as_str()?,
                a["body"].as_str()?
            ))
        };
        if q.contains("news") || q.contains("headline") {
            return latest(&["news"]).unwrap_or_else(|| {
                "No qualifying headline in my recent alerts. Check Market News for feed status."
                    .into()
            });
        }
        if q.contains("blocked") || q.contains("risk") {
            if let Some(reason) = latest(&["risk"]) {
                return format!("Latest risk alert: {reason}");
            }
            return format!(
                "Live trading status reflects the risk guardian. Current intel={intel}. Data quality={quality}. Dash never overrides risk blocks."
            );
        }
        if q.contains("call") || q.contains("put") || q.contains("setup") {
            if let Some(note) = latest(&["put_research", "call_research", "invalidation", "exit"]) {
                return format!("Current state: {intel}. Last research alert: {note}");
            }
            return format!(
                "Current research intel={intel}. Last signal_id={signal}. {bubble} Contract advice stays blocked unless live_options_eligible is true."
            );
        }
        if q.contains("waiting") || q.contains("why") {
            return format!(
                "Dash is in {intel}. {bubble} Waiting means confirmation or evidence is incomplete — not a trade call."
            );
        }
        if q.contains("news") || q.contains("economic") {
            return "News and economic calendar are observed via the news engine. Ask again after a news alert if none is active. Dash will not invent headlines.".into();
        }
        format!(
            "Monitoring SPY via the existing engine. Intel={intel}. Signal={signal}. Data={quality}. {bubble}"
        )
    }
}
