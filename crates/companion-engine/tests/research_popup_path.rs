//! Research-to-popup path using an isolated temp data directory (fixture DB).

use optiondesk_companion_engine::events::{ObservedMarketHealth, ObservedResearchEvent};
use optiondesk_companion_engine::monitor::CompanionMonitor;
use optiondesk_companion_engine::state::MarketIntelState;
use optiondesk_companion_engine::{CompanionEngine, CompanionSettings};

fn engine() -> CompanionEngine {
    let dir = tempfile::tempdir().unwrap();
    // Keep tempdir alive for engine lifetime by leaking path ownership into engine data_dir.
    // CompanionEngine::open only needs the path to exist for the test duration.
    let path = dir.into_path();
    CompanionEngine::open(path)
}

#[test]
fn call_watch_opens_alert_without_live_options() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "decision.updated".into(),
            signal_id: Some("sig-call".into()),
            from_state: None,
            to_state: Some("WATCH_CALL".into()),
            directional_state: Some("WATCH_CALL".into()),
            market_regime: Some("BullishTrend".into()),
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: Some("ORB watching".into()),
            symbol: "SPY".into(),
            strategy: Some("orb".into()),
            data_state: Some("DELAYED".into()),
            session: Some("regular".into()),
        },
    );
    let snap = eng.snapshot();
    assert_eq!(snap.market_intel, MarketIntelState::WatchCall);
    assert!(!snap.alerts.is_empty());
    assert!(!snap.alerts[0].live_options_eligible);
}

#[test]
fn put_watch_path() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "decision.updated".into(),
            signal_id: Some("sig-put".into()),
            from_state: None,
            to_state: None,
            directional_state: Some("WATCH_PUT".into()),
            market_regime: None,
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: None,
            symbol: "SPY".into(),
            strategy: Some("orb".into()),
            data_state: Some("OK".into()),
            session: Some("regular".into()),
        },
    );
    assert_eq!(eng.snapshot().market_intel, MarketIntelState::WatchPut);
}

#[test]
fn wait_does_not_spam_entry_watch() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "decision.updated".into(),
            signal_id: None,
            from_state: None,
            to_state: None,
            directional_state: Some("WAIT".into()),
            market_regime: None,
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: None,
            symbol: "SPY".into(),
            strategy: None,
            data_state: Some("OK".into()),
            session: Some("regular".into()),
        },
    );
    let snap = eng.snapshot();
    assert_eq!(snap.market_intel, MarketIntelState::WaitingForConfirmation);
    assert!(snap
        .alerts
        .iter()
        .all(|a| a.research_state != "WATCH_CALL" && a.research_state != "WATCH_PUT"));
}

#[test]
fn risk_heartbeat_then_invalidation_still_alerts() {
    let eng = engine();
    let mut settings = eng.settings().get();
    settings.alert_cooldown_seconds = 1;
    let _ = eng.update_settings(settings);

    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "risk.updated".into(),
            signal_id: Some("sig-1".into()),
            from_state: None,
            to_state: None,
            directional_state: None,
            market_regime: None,
            live_options_ok: Some(false),
            risk_reasons: vec!["QUOTE_STALE".into()],
            note: None,
            symbol: "SPY".into(),
            strategy: None,
            data_state: Some("STALE".into()),
            session: Some("regular".into()),
        },
    );
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "signal.invalidated".into(),
            signal_id: Some("sig-1".into()),
            from_state: Some("WATCHING".into()),
            to_state: Some("Invalidated".into()),
            directional_state: None,
            market_regime: None,
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: Some("lost ORB".into()),
            symbol: "SPY".into(),
            strategy: Some("orb".into()),
            data_state: Some("STALE".into()),
            session: Some("regular".into()),
        },
    );
    let snap = eng.snapshot();
    assert_eq!(snap.market_intel, MarketIntelState::InvalidationWarning);
    assert!(snap.alerts.iter().any(|a| a.category == "invalidation"));
}

#[test]
fn closed_session_rests() {
    let eng = engine();
    CompanionMonitor::on_market_health(
        &eng,
        &ObservedMarketHealth {
            provider_healthy: true,
            data_state: "OK".into(),
            session: "closed".into(),
            symbol: "SPY".into(),
        },
    );
    assert_eq!(eng.snapshot().market_intel, MarketIntelState::MarketClosed);
}

#[test]
fn settings_disable_stops_alerts() {
    let eng = engine();
    let mut s = CompanionSettings::default();
    s.enabled = false;
    eng.update_settings(s).unwrap();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "decision.updated".into(),
            signal_id: Some("x".into()),
            from_state: None,
            to_state: None,
            directional_state: Some("WATCH_CALL".into()),
            market_regime: None,
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: None,
            symbol: "SPY".into(),
            strategy: None,
            data_state: Some("OK".into()),
            session: Some("regular".into()),
        },
    );
    assert!(eng.list_alerts(10).is_empty());
}
