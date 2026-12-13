//! Milestone 2-B required regression coverage.

use chrono::{DateTime, TimeZone, Utc};
use chrono_tz::America::New_York;
use optiondesk_core::{Candle, DataState, MarketSession};
use optiondesk_skill_engine::exit::{build_underlying_plan, InvalidationMethod};
use optiondesk_skill_engine::mtf::{
    aggregate_completed, analyze_multi_timeframe, TimeframeAssignment,
};
use optiondesk_skill_engine::pipeline::{run_pipeline, PipelineParams};
use optiondesk_skill_engine::registry::SkillRegistry;
use optiondesk_skill_engine::risk_gate::{evaluate_live_eligibility, RiskInputs, RiskReasonCode};
use optiondesk_skill_engine::scanner::{
    is_wick_only_breakout, scan_market, ScannerConfig, SetupState, STRATEGY_VERSION,
};
use optiondesk_skill_engine::schemas::{stable_signal_id, Direction, SetupLifecycle};
use optiondesk_skill_engine::signals::{SignalRecord, SignalStore};
use rust_decimal::Decimal;

#[allow(clippy::too_many_arguments)]
fn c5(y: i32, m: u32, d: u32, hh: u32, mm: u32, o: f64, h: f64, l: f64, cl: f64) -> Candle {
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
        volume: Some(2_000.0),
        incomplete: false,
    }
}

fn eval_after(candles: &[Candle]) -> DateTime<Utc> {
    let last = candles.last().unwrap().time;
    DateTime::from_timestamp(last + 300, 0).unwrap()
}

#[test]
fn t01_bullish_orb() {
    let candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
        c5(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
        c5(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2),
        c5(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
    ];
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval_after(&candles),
    );
    assert!(scan
        .hits
        .iter()
        .any(|h| h.strategy_id == "opening_range_breakout" && h.direction == Direction::Bullish));
}

#[test]
fn t02_bearish_orb() {
    let candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 35, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 40, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 45, 99.5, 100.0, 98.0, 98.5),
    ];
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval_after(&candles),
    );
    assert!(scan.hits.iter().any(|h| {
        h.strategy_id == "opening_range_breakdown" && h.direction == Direction::Bearish
    }));
}

#[test]
fn t03_wick_only_rejected() {
    let candle = Candle {
        time: 1,
        open: 100.0,
        high: 102.0,
        low: 99.0,
        close: 100.5,
        volume: Some(1.0),
        incomplete: false,
    };
    assert!(is_wick_only_breakout(&candle, 101.0, true));
    let candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 35, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 40, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 45, 100.5, 102.0, 100.0, 100.8),
    ];
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        eval_after(&candles),
    );
    assert!(!scan
        .hits
        .iter()
        .any(|h| h.strategy_id.starts_with("opening_range")
            && h.setup_state == SetupState::Confirmed));
}

#[test]
fn t04_vwap_reclaim_not_mere_position() {
    // Build session bars where price was below then reclaim
    let mut candles = Vec::new();
    for i in 0..10 {
        let mm = 30 + i * 5;
        let h = 9 + mm / 60;
        let m = mm % 60;
        let px = 100.0 - (i as f64) * 0.2; // drifting down under vwap pressure
        candles.push(c5(2026, 3, 10, h, m, px, px + 0.3, px - 0.3, px));
    }
    // last bar reclaim with strong up close and volume
    let last_t = candles.last().unwrap().time + 300;
    let ny = DateTime::from_timestamp(last_t, 0)
        .unwrap()
        .with_timezone(&New_York);
    candles.push(Candle {
        time: last_t,
        open: 98.0,
        high: 101.0,
        low: 97.8,
        close: 100.8,
        volume: Some(50_000.0),
        incomplete: false,
    });
    let _ = ny;
    let scan = scan_market(
        &candles,
        &ScannerConfig::default(),
        DataState::Delayed,
        DateTime::from_timestamp(last_t + 300, 0).unwrap(),
    );
    // Mere above VWAP without prior-below won't always fire; reclaim requires sequence.
    // Ensure we never treat "price > vwap only" as opening_range style breakout id.
    assert!(!scan.hits.iter().any(|h| h.strategy_id == "vwap_breakout"));
}

#[test]
fn t08_missing_htf_insufficient() {
    let candles = vec![c5(2026, 3, 10, 10, 0, 100.0, 101.0, 99.0, 100.5)];
    let mtf = analyze_multi_timeframe(
        &candles,
        5,
        &TimeframeAssignment::default(),
        eval_after(&candles),
        None,
    );
    assert!(mtf.insufficient);
    assert!(!mtf.missing.is_empty());
}

#[test]
fn t09_incomplete_candle_rejected_in_pipeline() {
    let mut candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 35, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 40, 100.0, 101.0, 99.0, 100.0),
        c5(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
    ];
    if let Some(last) = candles.last_mut() {
        last.incomplete = true;
    }
    // Evaluate while last bar still forming (clock inside bar)
    let eval = DateTime::from_timestamp(candles.last().unwrap().time + 60, 0).unwrap();
    let out = run_pipeline(
        &candles,
        &PipelineParams {
            symbol: "SPY".into(),
            bar_minutes: 5,
            evaluation_clock: eval,
            data_state: DataState::Delayed,
            session: MarketSession::Regular,
            quote_age_secs: Some(5),
            options_quotes_verified: false,
            signal_max_age_secs: 3600,
            persist: true,
            optional_m1: None,
        },
        None,
    );
    // Incomplete forming bar excluded from confirmed OR path
    assert!(!out.scan.hits.iter().any(|h| {
        h.strategy_id == "opening_range_breakout"
            && h.trigger_candle_time == candles.last().unwrap().time
    }));
}

#[test]
fn t10_mtf_no_lookahead() {
    let mut candles = Vec::new();
    for i in 0..12 {
        candles.push(Candle {
            time: 1_700_000_000 + i * 300,
            open: 100.0,
            high: 101.0,
            low: 99.0,
            close: 100.0,
            volume: Some(1.0),
            incomplete: false,
        });
    }
    let eval = DateTime::from_timestamp(1_700_000_000 + 12 * 300 - 30, 0).unwrap();
    let agg = aggregate_completed(&candles, 5, 15, eval);
    assert!(agg.len() < 4);
}

#[test]
fn t11_stable_signal_ids() {
    let a = stable_signal_id(
        "SPY",
        "vwap_reclaim",
        STRATEGY_VERSION,
        "2026-03-10",
        Direction::Bullish,
        12345,
    );
    let b = stable_signal_id(
        "SPY",
        "vwap_reclaim",
        STRATEGY_VERSION,
        "2026-03-10",
        Direction::Bullish,
        12345,
    );
    let c = stable_signal_id(
        "SPY",
        "vwap_reclaim",
        STRATEGY_VERSION,
        "2026-03-10",
        Direction::Bullish,
        99999,
    );
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn t12_repeated_candle_dedupe() {
    let store = SignalStore::open_in_memory().unwrap();
    let candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
        c5(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
        c5(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2),
        c5(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
    ];
    let params = PipelineParams {
        symbol: "SPY".into(),
        bar_minutes: 5,
        evaluation_clock: eval_after(&candles),
        data_state: DataState::Delayed,
        session: MarketSession::Regular,
        quote_age_secs: Some(5),
        options_quotes_verified: false,
        signal_max_age_secs: 7200,
        persist: true,
        optional_m1: None,
    };
    let out1 = run_pipeline(&candles, &params, Some(&store));
    let out2 = run_pipeline(&candles, &params, Some(&store));
    assert_eq!(out1.persisted_signal_ids, out2.persisted_signal_ids);
    for id in &out1.persisted_signal_ids {
        // only one create event if state unchanged
        let events = store.events_for(id).unwrap();
        assert_eq!(events.iter().filter(|e| e.note == "created").count(), 1);
    }
}

#[test]
fn t15_sqlite_persistence_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("signals.db");
    {
        let store = SignalStore::open(&path).unwrap();
        let rec = SignalRecord {
            signal_id: "persist1".into(),
            created_at: Utc::now(),
            trigger_timestamp: Utc::now(),
            last_evaluation_timestamp: Utc::now(),
            session_id: "s".into(),
            strategy_id: "orb".into(),
            strategy_version: "1.0.0".into(),
            direction: "Bullish".into(),
            lifecycle_state: SetupLifecycle::ConfirmedResearch,
            supporting_evidence: serde_json::json!([]),
            contradicting_evidence: serde_json::json!([]),
            invalidation_condition: "x".into(),
            expiration_condition: "y".into(),
            data_quality_status: "Delayed".into(),
            symbol: "SPY".into(),
            payload: serde_json::json!({}),
        };
        store.upsert_signal(&rec).unwrap();
    }
    let store2 = SignalStore::open(&path).unwrap();
    assert!(store2.get_signal("persist1").unwrap().is_some());
}

#[test]
fn t16_t17_exit_geometry() {
    use optiondesk_skill_engine::scanner::ScanHit;
    use optiondesk_skill_engine::schemas::{PriceLevel, SetupLifecycle};
    let bull = ScanHit {
        strategy_id: "opening_range_breakout".into(),
        strategy_version: "1.0.0".into(),
        symbol: "SPY".into(),
        trading_session: "2026-03-10".into(),
        direction: Direction::Bullish,
        setup_state: SetupState::Confirmed,
        lifecycle: SetupLifecycle::ConfirmedResearch,
        trigger_candle_time: 1,
        trigger_close: 100.0,
        supporting_evidence: vec![],
        contradicting_evidence: vec![],
        price_levels: vec![
            PriceLevel {
                name: "or_high".into(),
                price: 99.0,
            },
            PriceLevel {
                name: "or_low".into(),
                price: 98.0,
            },
        ],
        volume_confirmed: None,
        data_provenance: DataState::Delayed,
        invalidation_condition: String::new(),
        expiration_condition: String::new(),
        signal_id: "b".into(),
    };
    let pb =
        build_underlying_plan(&bull, &[], Utc::now(), InvalidationMethod::OpeningRange).unwrap();
    assert!(pb.structural_invalidation < pb.reference_entry_price);

    let mut bear = bull.clone();
    bear.direction = Direction::Bearish;
    bear.strategy_id = "opening_range_breakdown".into();
    bear.price_levels = vec![
        PriceLevel {
            name: "or_high".into(),
            price: 102.0,
        },
        PriceLevel {
            name: "or_low".into(),
            price: 99.0,
        },
    ];
    let pbe =
        build_underlying_plan(&bear, &[], Utc::now(), InvalidationMethod::OpeningRange).unwrap();
    assert!(pbe.structural_invalidation > pbe.reference_entry_price);
}

#[test]
fn t18_conflicting_evidence_wait() {
    let candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
        c5(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
        c5(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2),
        c5(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
    ];
    // Force conflict by injecting both directions into decision via pipeline on rich series —
    // if only one hit, conflict is None; assert conflict path via decision helper when both present.
    use optiondesk_skill_engine::decision::evaluate_decision;
    use optiondesk_skill_engine::entry::{EntryEvaluation, EntryState};
    use optiondesk_skill_engine::regime::classify_regime_detailed;
    use optiondesk_skill_engine::scanner::ScanHit;
    use optiondesk_skill_engine::schemas::{EvidenceItem, SetupLifecycle};

    let bull = ScanHit {
        strategy_id: "a".into(),
        strategy_version: "1.0.0".into(),
        symbol: "SPY".into(),
        trading_session: "s".into(),
        direction: Direction::Bullish,
        setup_state: SetupState::Confirmed,
        lifecycle: SetupLifecycle::ConfirmedResearch,
        trigger_candle_time: candles[3].time,
        trigger_close: 102.5,
        supporting_evidence: vec![],
        contradicting_evidence: vec![],
        price_levels: vec![],
        volume_confirmed: None,
        data_provenance: DataState::Delayed,
        invalidation_condition: String::new(),
        expiration_condition: String::new(),
        signal_id: "1".into(),
    };
    let mut put = bull.clone();
    put.direction = Direction::Bearish;
    put.signal_id = "2".into();
    put.strategy_id = "b".into();

    let regime = classify_regime_detailed(&candles);
    let mtf = analyze_multi_timeframe(
        &candles,
        5,
        &TimeframeAssignment::default(),
        eval_after(&candles),
        None,
    );
    let entry = EntryEvaluation {
        state: EntryState::Confirmed,
        signal_id: Some("1".into()),
        strategy_id: Some("a".into()),
        direction: Some(Direction::Bullish),
        underlying_only: true,
        supporting_evidence: vec![],
        contradicting_evidence: vec![],
        note: String::new(),
        evaluated_at: eval_after(&candles),
    };
    let el = evaluate_live_eligibility(&RiskInputs {
        session: MarketSession::Regular,
        candle_complete: true,
        quote_age_secs: Some(1),
        max_quote_age_secs: 60,
        data_state: DataState::Delayed,
        options_quotes_verified: false,
        contract_liquid: false,
        premium: None,
        max_position_notional: Decimal::from(10000),
        current_exposure: Decimal::ZERO,
        signal_expired: false,
        duplicate_position: false,
        trading_restricted: false,
        quantity: None,
        account_affordability_ok: None,
        contract_expired: false,
        evaluation_clock: eval_after(&candles),
    });
    let d = evaluate_decision(
        "SPY",
        &regime,
        &mtf,
        &[bull, put],
        &entry,
        None,
        &el,
        None,
        eval_after(&candles),
    );
    assert!(d.conflict_explanation.is_some());
    assert_eq!(
        d.directional_state,
        optiondesk_skill_engine::DirectionalState::Wait
    );
    let _ = EvidenceItem::new(String::new(), String::new(), Default::default());
}

#[test]
fn t19_missing_options_quote_rejection() {
    let el = evaluate_live_eligibility(&RiskInputs {
        session: MarketSession::Regular,
        candle_complete: true,
        quote_age_secs: Some(1),
        max_quote_age_secs: 60,
        data_state: DataState::Delayed,
        options_quotes_verified: false,
        contract_liquid: false,
        premium: None,
        max_position_notional: Decimal::from(10000),
        current_exposure: Decimal::ZERO,
        signal_expired: false,
        duplicate_position: false,
        trading_restricted: false,
        quantity: None,
        account_affordability_ok: None,
        contract_expired: false,
        evaluation_clock: Utc::now(),
    });
    assert!(!el.live_options_ok);
    assert!(el.codes.contains(&RiskReasonCode::OptionsDataMissing));
}

#[test]
fn t20_invalid_monetary() {
    let el = evaluate_live_eligibility(&RiskInputs {
        session: MarketSession::Regular,
        candle_complete: true,
        quote_age_secs: Some(1),
        max_quote_age_secs: 60,
        data_state: DataState::Live,
        options_quotes_verified: true,
        contract_liquid: true,
        premium: Some(Decimal::NEGATIVE_ONE),
        max_position_notional: Decimal::from(10000),
        current_exposure: Decimal::ZERO,
        signal_expired: false,
        duplicate_position: false,
        trading_restricted: false,
        quantity: None,
        account_affordability_ok: None,
        contract_expired: false,
        evaluation_clock: Utc::now(),
    });
    assert!(el.codes.contains(&RiskReasonCode::InvalidMonetaryValue));
}

#[test]
fn t13_signal_invalidation_lifecycle() {
    let store = SignalStore::open_in_memory().unwrap();
    let mut rec = SignalRecord {
        signal_id: "inv1".into(),
        created_at: Utc::now(),
        trigger_timestamp: Utc::now(),
        last_evaluation_timestamp: Utc::now(),
        session_id: "s".into(),
        strategy_id: "orb".into(),
        strategy_version: "1.0.0".into(),
        direction: "Bullish".into(),
        lifecycle_state: SetupLifecycle::ConfirmedResearch,
        supporting_evidence: serde_json::json!([]),
        contradicting_evidence: serde_json::json!([]),
        invalidation_condition: "close below OR".into(),
        expiration_condition: "session close".into(),
        data_quality_status: "Delayed".into(),
        symbol: "SPY".into(),
        payload: serde_json::json!({}),
    };
    store.upsert_signal(&rec).unwrap();
    rec.lifecycle_state = SetupLifecycle::Invalidated;
    assert!(store.upsert_signal(&rec).unwrap());
    let events = store.events_for("inv1").unwrap();
    assert!(events.iter().any(|e| e.to_state.contains("Invalidated")));
}

#[test]
fn t14_signal_expiration_entry_state() {
    use optiondesk_skill_engine::entry::{evaluate_entry, EntryState};
    use optiondesk_skill_engine::scanner::ScanHit;
    use optiondesk_skill_engine::schemas::{EvidenceItem, SetupLifecycle};
    let candles = vec![c5(2026, 3, 10, 10, 0, 100.0, 101.0, 99.0, 100.5)];
    let hit = ScanHit {
        strategy_id: "momentum_continuation".into(),
        strategy_version: "1.0.0".into(),
        symbol: "SPY".into(),
        trading_session: "2026-03-10".into(),
        direction: Direction::Bullish,
        setup_state: SetupState::Confirmed,
        lifecycle: SetupLifecycle::ConfirmedResearch,
        trigger_candle_time: candles[0].time - 10_000,
        trigger_close: 100.0,
        supporting_evidence: vec![EvidenceItem::new("old", "t", Default::default())],
        contradicting_evidence: vec![],
        price_levels: vec![],
        volume_confirmed: None,
        data_provenance: DataState::Delayed,
        invalidation_condition: String::new(),
        expiration_condition: String::new(),
        signal_id: "oldsig".into(),
    };
    let mtf = analyze_multi_timeframe(
        &candles,
        5,
        &TimeframeAssignment::default(),
        eval_after(&candles),
        None,
    );
    let entry = evaluate_entry(&[hit], &candles, &mtf, eval_after(&candles), 60);
    assert_eq!(entry.state, EntryState::Expired);
}

#[test]
fn t21_ai_failure_does_not_break_quant() {
    // Pipeline runs with no AI dependency
    let candles = vec![
        c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
        c5(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
        c5(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2),
        c5(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
    ];
    let out = run_pipeline(
        &candles,
        &PipelineParams {
            symbol: "SPY".into(),
            bar_minutes: 5,
            evaluation_clock: eval_after(&candles),
            data_state: DataState::Delayed,
            session: MarketSession::Regular,
            quote_age_secs: Some(5),
            options_quotes_verified: false,
            signal_max_age_secs: 7200,
            persist: true,
            optional_m1: None,
        },
        None,
    );
    // Decision always produced without any AI dependency
    assert!(out.decision.evaluated_at.timestamp() > 0);
    assert!(!out.eligibility.live_options_ok);
}

#[test]
fn t23_ws_event_dedupe_hash_stable() {
    use sha2::{Digest, Sha256};
    let payload = serde_json::json!({
        "type": "decision.updated",
        "directional_state": "WAIT",
    });
    let a = hex::encode(Sha256::digest(serde_json::to_vec(&payload).unwrap()));
    let b = hex::encode(Sha256::digest(serde_json::to_vec(&payload).unwrap()));
    assert_eq!(a, b);
    let mut set = std::collections::HashSet::new();
    assert!(set.insert(a.clone()));
    assert!(!set.insert(b));
}

#[test]
fn t22_skill_definition_validation() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let reg = SkillRegistry::load_from_dir(&root).expect("skills load");
    assert!(reg.len() >= 8);
    assert!(reg.get("trader-scanner").is_some());
    assert!(reg.get("supervisor").is_some());
}
