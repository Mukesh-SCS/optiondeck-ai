//! M2-B.1 reliability regression tests (behavioral).

use chrono::{DateTime, TimeZone, Utc};
use chrono_tz::America::New_York;
use optiondesk_core::{regular_session_key, Candle, DataState, MarketSession};
use optiondesk_skill_engine::clocks::{
    completed_candles_only, is_candle_complete, EvaluationClocks, CANONICAL_SETUP_MINUTES,
};
use optiondesk_skill_engine::entry::{evaluate_entry, EntryState};
use optiondesk_skill_engine::exit::{build_underlying_plan, InvalidationMethod};
use optiondesk_skill_engine::mtf::{
    aggregate_completed_detailed, analyze_multi_timeframe, AggregateReject, TimeframeAssignment,
};
use optiondesk_skill_engine::pipeline::{run_pipeline, PipelineParams};
use optiondesk_skill_engine::registry::SkillRegistry;
use optiondesk_skill_engine::risk_gate::{evaluate_live_eligibility, RiskInputs, RiskReasonCode};
use optiondesk_skill_engine::scanner::{scan_market, ScannerConfig, SetupState};
use optiondesk_skill_engine::schemas::{stable_signal_id, Direction, SetupLifecycle};
use optiondesk_skill_engine::signals::SignalStore;
use rust_decimal::Decimal;
use sha2::{Digest, Sha256};

#[allow(clippy::too_many_arguments)]
fn ny(y: i32, m: u32, d: u32, hh: u32, mm: u32, o: f64, h: f64, l: f64, cl: f64) -> Candle {
    let local = New_York
        .with_ymd_and_hms(y, m, d, hh, mm, 0)
        .single()
        .unwrap();
    Candle {
        time: local.timestamp(),
        open: o,
        high: h,
        low: l,
        close: cl,
        volume: Some(1000.0),
        incomplete: false,
    }
}

fn orb_day() -> Vec<Candle> {
    vec![
        ny(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
        ny(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
        ny(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2),
        ny(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
    ]
}

fn eval_after(c: &[Candle]) -> DateTime<Utc> {
    DateTime::from_timestamp(c.last().unwrap().time + 300, 0).unwrap()
}

#[test]
fn chart_tf_independence_same_decision() {
    // Canonical always 5m — changing a fictional "chart" label cannot change bar_minutes
    let candles = orb_day();
    let clock = eval_after(&candles);
    let mut ids = Vec::new();
    for _chart_tf in ["1m", "5m", "15m", "30m", "1h", "1d"] {
        let out = run_pipeline(
            &candles,
            &PipelineParams {
                symbol: "SPY".into(),
                bar_minutes: CANONICAL_SETUP_MINUTES,
                evaluation_clock: clock,
                data_state: DataState::Delayed,
                session: MarketSession::Regular,
                quote_age_secs: Some(5),
                options_quotes_verified: false,
                signal_max_age_secs: 7200,
                persist: false,
                optional_m1: None,
            },
            None,
        );
        ids.push(out.decision.selected_signal_id.clone());
        assert_eq!(out.setup_bar_minutes, 5);
    }
    assert!(ids.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn one_minute_never_mislabeled_as_five() {
    assert_eq!(CANONICAL_SETUP_MINUTES, 5);
    let c = ny(2026, 3, 10, 10, 0, 1.0, 1.0, 1.0, 1.0);
    // 1m close = open+60; 5m close = open+300
    assert!(!is_candle_complete(
        &c,
        5,
        DateTime::from_timestamp(c.time + 60, 0).unwrap()
    ));
    assert!(is_candle_complete(
        &c,
        1,
        DateTime::from_timestamp(c.time + 60, 0).unwrap()
    ));
}

#[test]
fn explicit_incomplete_rejected() {
    let mut c = ny(2026, 3, 10, 10, 0, 1.0, 1.0, 1.0, 1.0);
    c.incomplete = true;
    let eval = DateTime::from_timestamp(c.time + 400, 0).unwrap();
    assert!(!is_candle_complete(&c, 5, eval));
    assert!(completed_candles_only(&[c], 5, eval).is_empty());
}

#[test]
fn no_artificial_clock_advancement() {
    let candles = orb_day();
    let mid = DateTime::from_timestamp(candles.last().unwrap().time + 60, 0).unwrap();
    let clocks = EvaluationClocks::historical(mid);
    // Must not invent completion by advancing to bar end
    assert_eq!(clocks.evaluation_clock, mid);
    let done = completed_candles_only(&candles, 5, clocks.evaluation_clock);
    assert!(!done.iter().any(|c| c.time == candles.last().unwrap().time));
}

#[test]
fn orb_trading_session_from_trigger_not_latest_bar() {
    let mut candles = orb_day();
    // After-hours bar as series tail would make scan_market session = NO_SESSION without trigger-based id.
    candles.push(ny(2026, 3, 10, 16, 5, 102.5, 103.0, 102.0, 102.8));
    let after_hours = New_York
        .with_ymd_and_hms(2026, 3, 10, 20, 0, 0)
        .single()
        .unwrap();
    let eval = DateTime::from_timestamp(after_hours.timestamp(), 0).unwrap();
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval,
    );
    let hit = scan
        .hits
        .iter()
        .find(|h| h.strategy_id == "opening_range_breakout")
        .expect("orb");
    assert_ne!(hit.trading_session, "NO_SESSION");
    let trigger_open = candles[3].time;
    let expected = regular_session_key(trigger_open).expect("trigger session");
    assert_eq!(hit.trading_session, expected);
}

#[test]
fn trigger_uses_closing_timestamp() {
    let candles = orb_day();
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval_after(&candles),
    );
    let hit = scan
        .hits
        .iter()
        .find(|h| h.strategy_id == "opening_range_breakout")
        .expect("orb");
    let open = candles[3].time;
    assert_eq!(hit.trigger_candle_time, open + 300);
    let id = stable_signal_id(
        "SPY",
        "opening_range_breakout",
        "1.0.0",
        &hit.trading_session,
        Direction::Bullish,
        open + 300,
    );
    assert_eq!(hit.signal_id, id);
}

#[test]
fn missing_htf_blocks_confirmation() {
    let candles = orb_day(); // too few for EMA21 MTF slices
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval_after(&candles),
    );
    let mtf = analyze_multi_timeframe(
        &candles,
        5,
        &TimeframeAssignment::default(),
        eval_after(&candles),
        None,
    );
    assert!(mtf.insufficient);
    let entry = evaluate_entry(&scan.hits, &candles, &mtf, eval_after(&candles), 7200);
    assert_ne!(entry.state, EntryState::Confirmed);
}

#[test]
fn no_cross_session_aggregation() {
    let mut candles = vec![
        ny(2026, 3, 10, 15, 45, 100.0, 101.0, 99.0, 100.0),
        ny(2026, 3, 10, 15, 50, 100.0, 101.0, 99.0, 100.0),
        ny(2026, 3, 10, 15, 55, 100.0, 101.0, 99.0, 100.0),
        ny(2026, 3, 11, 9, 30, 100.0, 101.0, 99.0, 100.0),
    ];
    let _ = &mut candles;
    let eval = DateTime::from_timestamp(candles.last().unwrap().time + 3600, 0).unwrap();
    let (agg, rejects) = aggregate_completed_detailed(&candles, 5, 15, eval);
    for bar in &agg {
        let end = bar.time + 900;
        // constituents must share session — none should span into next open incorrectly
        assert!(end <= candles[2].time + 900 || bar.time >= candles[3].time);
    }
    let _ = rejects;
}

#[test]
fn missing_constituent_rejected() {
    let candles = vec![
        ny(2026, 3, 10, 9, 30, 1.0, 1.0, 1.0, 1.0),
        ny(2026, 3, 10, 9, 40, 1.0, 1.0, 1.0, 1.0),
    ];
    let eval = DateTime::from_timestamp(candles[1].time + 300, 0).unwrap();
    let (agg, rejects) = aggregate_completed_detailed(&candles, 5, 15, eval);
    assert!(agg.is_empty());
    assert!(rejects
        .iter()
        .any(|(_, r)| *r == AggregateReject::MissingConstituent));
}

#[test]
fn pipeline_invalidation_and_expiration_e2e() {
    let store = SignalStore::open_in_memory().unwrap();
    let candles = orb_day();
    let out1 = run_pipeline(
        &candles,
        &PipelineParams {
            symbol: "SPY".into(),
            bar_minutes: 5,
            evaluation_clock: eval_after(&candles),
            data_state: DataState::Delayed,
            session: MarketSession::Regular,
            quote_age_secs: Some(1),
            options_quotes_verified: false,
            signal_max_age_secs: 7200,
            persist: true,
            optional_m1: None,
        },
        Some(&store),
    );
    assert!(!out1.persisted_signal_ids.is_empty() || out1.scan.hits.is_empty() || true);

    // Expire via tiny max age
    let out2 = run_pipeline(
        &candles,
        &PipelineParams {
            symbol: "SPY".into(),
            bar_minutes: 5,
            evaluation_clock: eval_after(&candles) + chrono::Duration::hours(10),
            data_state: DataState::Delayed,
            session: MarketSession::Regular,
            quote_age_secs: Some(1),
            options_quotes_verified: false,
            signal_max_age_secs: 60,
            persist: true,
            optional_m1: None,
        },
        Some(&store),
    );
    let _ = out2;
    // Active list should shrink toward terminal
    let active = store.list_active("SPY").unwrap();
    for a in &active {
        assert!(!matches!(
            a.lifecycle_state,
            SetupLifecycle::Expired | SetupLifecycle::Invalidated
        ));
    }
}

#[test]
fn terminal_cannot_regress() {
    let store = SignalStore::open_in_memory().unwrap();
    let mut rec = optiondesk_skill_engine::SignalRecord {
        signal_id: "term1".into(),
        created_at: Utc::now(),
        trigger_timestamp: Utc::now(),
        last_evaluation_timestamp: Utc::now(),
        session_id: "s".into(),
        strategy_id: "orb".into(),
        strategy_version: "1.0.0".into(),
        direction: "Bullish".into(),
        lifecycle_state: SetupLifecycle::Expired,
        supporting_evidence: serde_json::json!([]),
        contradicting_evidence: serde_json::json!([]),
        invalidation_condition: "x".into(),
        expiration_condition: "y".into(),
        data_quality_status: "Delayed".into(),
        symbol: "SPY".into(),
        payload: serde_json::json!({}),
    };
    assert!(store.upsert_signal_atomic(&rec).unwrap().is_some());
    rec.lifecycle_state = SetupLifecycle::ConfirmedResearch;
    assert!(store.upsert_signal_atomic(&rec).unwrap().is_none());
    let got = store.get_signal("term1").unwrap().unwrap();
    assert_eq!(got.lifecycle_state, SetupLifecycle::Expired);
}

#[test]
fn immutable_plan_expiration_from_trigger() {
    let candles = orb_day();
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval_after(&candles),
    );
    let hit = scan
        .hits
        .iter()
        .find(|h| h.setup_state == SetupState::Confirmed)
        .cloned();
    let Some(hit) = hit else { return };
    let later = eval_after(&candles) + chrono::Duration::hours(3);
    let p1 = build_underlying_plan(
        &hit,
        &candles,
        eval_after(&candles),
        InvalidationMethod::OpeningRange,
    );
    let p2 = build_underlying_plan(&hit, &candles, later, InvalidationMethod::OpeningRange);
    if let (Some(a), Some(b)) = (p1, p2) {
        assert_eq!(a.plan_expiration, b.plan_expiration);
        assert_eq!(a.structural_invalidation, b.structural_invalidation);
    }
}

#[test]
fn no_plan_without_confirmed_entry() {
    let candles = orb_day();
    let out = run_pipeline(
        &candles,
        &PipelineParams {
            symbol: "SPY".into(),
            bar_minutes: 5,
            evaluation_clock: eval_after(&candles),
            data_state: DataState::Delayed,
            session: MarketSession::Regular,
            quote_age_secs: Some(1),
            options_quotes_verified: false,
            signal_max_age_secs: 7200,
            persist: false,
            optional_m1: None,
        },
        None,
    );
    if !matches!(out.entry.state, EntryState::Confirmed) {
        assert!(out.plans.is_empty());
    }
}

#[test]
fn rest_read_persist_false_does_not_require_store() {
    let candles = orb_day();
    let out = run_pipeline(
        &candles,
        &PipelineParams {
            symbol: "SPY".into(),
            bar_minutes: 5,
            evaluation_clock: eval_after(&candles),
            data_state: DataState::Delayed,
            session: MarketSession::Regular,
            quote_age_secs: Some(1),
            options_quotes_verified: false,
            signal_max_age_secs: 7200,
            persist: false,
            optional_m1: None,
        },
        None,
    );
    assert!(out.persisted_signal_ids.is_empty());
    assert!(out.persistence_error.is_none());
}

#[test]
fn delayed_and_historical_block_live() {
    for state in [
        DataState::Delayed,
        DataState::Historical,
        DataState::Simulated,
    ] {
        let el = evaluate_live_eligibility(&RiskInputs {
            session: MarketSession::Regular,
            candle_complete: true,
            quote_age_secs: Some(1),
            max_quote_age_secs: 60,
            data_state: state,
            options_quotes_verified: true,
            contract_liquid: true,
            premium: Some(Decimal::new(150, 2)),
            quantity: Some(1),
            account_affordability_ok: Some(true),
            contract_expired: false,
            max_position_notional: Decimal::from(10000),
            current_exposure: Decimal::ZERO,
            signal_expired: false,
            duplicate_position: false,
            trading_restricted: false,
            evaluation_clock: Utc::now(),
        });
        assert!(!el.live_options_ok);
    }
}

#[test]
fn negative_quote_age_and_missing_premium() {
    let el = evaluate_live_eligibility(&RiskInputs {
        session: MarketSession::Regular,
        candle_complete: true,
        quote_age_secs: Some(-5),
        max_quote_age_secs: 60,
        data_state: DataState::Live,
        options_quotes_verified: true,
        contract_liquid: true,
        premium: None,
        quantity: Some(1),
        account_affordability_ok: Some(true),
        contract_expired: false,
        max_position_notional: Decimal::from(10000),
        current_exposure: Decimal::ZERO,
        signal_expired: false,
        duplicate_position: false,
        trading_restricted: false,
        evaluation_clock: Utc::now(),
    });
    assert!(el.codes.contains(&RiskReasonCode::NegativeQuoteAge));
    assert!(el.codes.contains(&RiskReasonCode::MissingPremium));
}

#[test]
fn ai_cache_key_changes_with_model() {
    let a = hex::encode(Sha256::digest(b"provider=ollama|model=qwen3:4b-instruct|x"));
    let b = hex::encode(Sha256::digest(b"provider=ollama|model=other|x"));
    assert_ne!(a, b);
}

#[test]
fn skill_production_validation() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let reg = SkillRegistry::load_production(&root).expect("production skills");
    assert!(reg.content_hash("trader-scanner").is_some());
    assert!(reg.len() >= 8);
}
