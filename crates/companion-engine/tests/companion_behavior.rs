use optiondesk_companion_engine::events::{ObservedMarketHealth, ObservedResearchEvent};
use optiondesk_companion_engine::monitor::CompanionMonitor;
use optiondesk_companion_engine::state::MarketIntelState;
use optiondesk_companion_engine::{CompanionEngine, CompanionSettings};

fn engine() -> CompanionEngine {
    let dir = tempfile::tempdir().unwrap();
    CompanionEngine::open(dir.path().to_path_buf())
}

#[test]
fn research_signal_sets_watch_call() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "decision.updated".into(),
            signal_id: Some("sig-1".into()),
            from_state: None,
            to_state: Some("WATCH_CALL".into()),
            directional_state: Some("WATCH_CALL".into()),
            market_regime: Some("BullishTrend".into()),
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: Some("Opening range breakout watching".into()),
            symbol: "SPY".into(),
            strategy: Some("orb".into()),
            data_state: Some("OK".into()),
            session: Some("regular".into()),
        },
    );
    let snap = eng.snapshot();
    assert_eq!(snap.market_intel, MarketIntelState::WatchCall);
    assert!(!snap.alerts.is_empty());
    assert!(!snap.alerts[0].live_options_eligible);
    assert!(snap.alerts[0].body.contains("blocked") || snap.alerts[0].body.contains("Contract"));
}

#[test]
fn duplicate_events_dedupe_alerts() {
    let eng = engine();
    let mut settings = eng.settings().get();
    settings.alert_cooldown_seconds = 300;
    let _ = eng.update_settings(settings);

    let ev = ObservedResearchEvent {
        event_type: "decision.updated".into(),
        signal_id: Some("sig-dup".into()),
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
    };
    CompanionMonitor::on_research(&eng, &ev);
    CompanionMonitor::on_research(&eng, &ev);
    assert_eq!(eng.list_alerts(10).len(), 1);
}

#[test]
fn expired_signal_does_not_create_entry_watch() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "signal.expired".into(),
            signal_id: Some("sig-x".into()),
            from_state: Some("WATCHING".into()),
            to_state: Some("Expired".into()),
            directional_state: None,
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
    let snap = eng.snapshot();
    assert_eq!(snap.market_intel, MarketIntelState::WaitingForConfirmation);
    assert!(snap
        .alerts
        .iter()
        .all(|a| a.research_state != "WATCH_CALL" && a.research_state != "WATCH_PUT"));
}

#[test]
fn invalidation_triggers_warning() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "signal.invalidated".into(),
            signal_id: Some("sig-inv".into()),
            from_state: Some("CONFIRMED".into()),
            to_state: Some("Invalidated".into()),
            directional_state: None,
            market_regime: None,
            live_options_ok: Some(false),
            risk_reasons: vec![],
            note: Some("Price lost ORB level".into()),
            symbol: "SPY".into(),
            strategy: Some("orb".into()),
            data_state: Some("OK".into()),
            session: Some("regular".into()),
        },
    );
    assert_eq!(eng.snapshot().market_intel, MarketIntelState::InvalidationWarning);
}

#[test]
fn market_closed_rests() {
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
fn provider_failure_sets_offline() {
    let eng = engine();
    CompanionMonitor::on_market_health(
        &eng,
        &ObservedMarketHealth {
            provider_healthy: false,
            data_state: "UNAVAILABLE".into(),
            session: "regular".into(),
            symbol: "SPY".into(),
        },
    );
    assert_eq!(eng.snapshot().market_intel, MarketIntelState::ProviderOffline);
}

#[test]
fn settings_persist() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let eng = CompanionEngine::open(path.clone());
    let mut s = CompanionSettings::default();
    s.pet_name = "Bolt".into();
    s.call_research_alerts = false;
    eng.update_settings(s).unwrap();
    let eng2 = CompanionEngine::open(path);
    assert_eq!(eng2.settings().get().pet_name, "Bolt");
    assert!(!eng2.settings().get().call_research_alerts);
}

#[test]
fn risk_block_sets_critical() {
    let eng = engine();
    CompanionMonitor::on_research(
        &eng,
        &ObservedResearchEvent {
            event_type: "risk.updated".into(),
            signal_id: None,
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
    assert_eq!(eng.snapshot().market_intel, MarketIntelState::RiskBlocked);
}
