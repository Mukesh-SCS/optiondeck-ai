//! End-to-end research pipeline with active-signal reconciliation.

use chrono::{DateTime, Utc};
use optiondesk_core::{Candle, DataState, MarketSession};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::clocks::{completed_candles_only, latest_is_forming, CANONICAL_SETUP_MINUTES};
use crate::decision::{evaluate_decision, DecisionSnapshot};
use crate::entry::{evaluate_entry, EntryEvaluation, EntryState};
use crate::exit::{build_underlying_plan, InvalidationMethod, UnderlyingTradePlan};
use crate::mtf::{analyze_multi_timeframe, MultiTimeframeContext, TimeframeAssignment};
use crate::regime::{classify_regime_detailed, RegimeReport};
use crate::risk_gate::{evaluate_live_eligibility, LiveEligibility, RiskInputs};
use crate::scanner::{scan_market, ScanHit, ScanResult, ScannerConfig, SetupState};
use crate::schemas::SetupLifecycle;
use crate::signals::{SignalRecord, SignalStore, SignalTransition};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineOutput {
    pub scan: ScanResult,
    pub regime: RegimeReport,
    pub mtf: MultiTimeframeContext,
    pub entry: EntryEvaluation,
    pub plans: Vec<UnderlyingTradePlan>,
    pub decision: DecisionSnapshot,
    pub eligibility: LiveEligibility,
    pub persisted_signal_ids: Vec<String>,
    pub transitions: Vec<SignalTransition>,
    pub persistence_error: Option<String>,
    pub setup_bar_minutes: u32,
}

#[derive(Debug, Clone)]
pub struct PipelineParams {
    pub symbol: String,
    /// Always canonical 5m for strategy; chart TF must not override.
    pub bar_minutes: u32,
    pub evaluation_clock: DateTime<Utc>,
    pub data_state: DataState,
    pub session: MarketSession,
    pub quote_age_secs: Option<i64>,
    pub options_quotes_verified: bool,
    pub signal_max_age_secs: i64,
    pub persist: bool,
    pub optional_m1: Option<Vec<Candle>>,
}

impl Default for PipelineParams {
    fn default() -> Self {
        Self {
            symbol: "SPY".into(),
            bar_minutes: CANONICAL_SETUP_MINUTES,
            evaluation_clock: Utc::now(),
            data_state: DataState::Delayed,
            session: MarketSession::Unknown,
            quote_age_secs: None,
            options_quotes_verified: false,
            signal_max_age_secs: 6 * 3600,
            persist: true,
            optional_m1: None,
        }
    }
}

fn is_terminal(s: SetupLifecycle) -> bool {
    matches!(
        s,
        SetupLifecycle::Invalidated | SetupLifecycle::Expired | SetupLifecycle::Blocked
    )
}

fn hit_to_record(
    hit: &ScanHit,
    lifecycle: SetupLifecycle,
    eval: DateTime<Utc>,
    created_at: DateTime<Utc>,
) -> SignalRecord {
    SignalRecord {
        signal_id: hit.signal_id.clone(),
        created_at,
        trigger_timestamp: DateTime::from_timestamp(hit.trigger_candle_time, 0).unwrap_or(eval),
        last_evaluation_timestamp: eval,
        session_id: hit.trading_session.clone(),
        strategy_id: hit.strategy_id.clone(),
        strategy_version: hit.strategy_version.clone(),
        direction: format!("{:?}", hit.direction),
        lifecycle_state: lifecycle,
        supporting_evidence: serde_json::to_value(&hit.supporting_evidence).unwrap_or_default(),
        contradicting_evidence: serde_json::to_value(&hit.contradicting_evidence)
            .unwrap_or_default(),
        invalidation_condition: hit.invalidation_condition.clone(),
        expiration_condition: hit.expiration_condition.clone(),
        data_quality_status: format!("{:?}", hit.data_provenance),
        symbol: hit.symbol.clone(),
        payload: serde_json::to_value(hit).unwrap_or_default(),
    }
}

pub fn run_pipeline(
    candles: &[Candle],
    params: &PipelineParams,
    store: Option<&SignalStore>,
) -> PipelineOutput {
    let bar_minutes = if params.bar_minutes == 0 {
        CANONICAL_SETUP_MINUTES
    } else {
        params.bar_minutes
    };
    let cfg = ScannerConfig {
        symbol: params.symbol.clone(),
        or_minutes: 15,
        bar_minutes,
        volume_confirm_lookback: Some(20),
    };

    let completed = completed_candles_only(candles, bar_minutes, params.evaluation_clock);
    let latest_forming = latest_is_forming(candles, bar_minutes, params.evaluation_clock);

    let scan = scan_market(&completed, &cfg, params.data_state, params.evaluation_clock);
    let regime = classify_regime_detailed(&completed);
    let m1_ref = params.optional_m1.as_deref();
    let mtf = analyze_multi_timeframe(
        &completed,
        bar_minutes,
        &TimeframeAssignment::default(),
        params.evaluation_clock,
        m1_ref,
    );
    let entry = evaluate_entry(
        &scan.hits,
        &completed,
        &mtf,
        params.evaluation_clock,
        params.signal_max_age_secs,
    );

    let eligibility = evaluate_live_eligibility(&RiskInputs {
        session: params.session,
        candle_complete: !latest_forming,
        quote_age_secs: params.quote_age_secs,
        max_quote_age_secs: 120,
        data_state: params.data_state,
        options_quotes_verified: params.options_quotes_verified,
        contract_liquid: false,
        premium: None,
        quantity: None,
        account_affordability_ok: None,
        contract_expired: false,
        max_position_notional: Decimal::from(10_000),
        current_exposure: Decimal::ZERO,
        signal_expired: matches!(entry.state, EntryState::Expired),
        duplicate_position: false,
        trading_restricted: false,
        evaluation_clock: params.evaluation_clock,
    });

    let mut plans = Vec::new();
    if matches!(entry.state, EntryState::Confirmed) {
        if let Some(h) = scan
            .hits
            .iter()
            .find(|h| entry.signal_id.as_ref() == Some(&h.signal_id))
        {
            let method = if h.strategy_id.contains("opening_range") {
                InvalidationMethod::OpeningRange
            } else if h.strategy_id.contains("support") || h.strategy_id.contains("resistance") {
                InvalidationMethod::SupportResistance
            } else {
                InvalidationMethod::Swing
            };
            if let Some(plan) =
                build_underlying_plan(h, &completed, params.evaluation_clock, method)
            {
                plans.push(plan);
            }
        }
    }

    let decision = evaluate_decision(
        &params.symbol,
        &regime,
        &mtf,
        &scan.hits,
        &entry,
        plans.first(),
        &eligibility,
        scan.data_timestamp,
        params.evaluation_clock,
    );

    let mut persisted = Vec::new();
    let mut transitions = Vec::new();
    let mut persistence_error = None;

    if params.persist {
        if let Some(store) = store {
            match reconcile_signals(
                store,
                &params.symbol,
                &scan.hits,
                &entry,
                &plans,
                &completed,
                params,
            ) {
                Ok((ids, tr)) => {
                    persisted = ids;
                    transitions = tr;
                }
                Err(e) => persistence_error = Some(e),
            }
        }
    }

    PipelineOutput {
        scan,
        regime,
        mtf,
        entry,
        plans,
        decision,
        eligibility,
        persisted_signal_ids: persisted,
        transitions,
        persistence_error,
        setup_bar_minutes: bar_minutes,
    }
}

fn reconcile_signals(
    store: &SignalStore,
    symbol: &str,
    hits: &[ScanHit],
    entry: &EntryEvaluation,
    plans: &[UnderlyingTradePlan],
    completed: &[Candle],
    params: &PipelineParams,
) -> Result<(Vec<String>, Vec<SignalTransition>), String> {
    let mut transitions = Vec::new();
    let mut ids = Vec::new();
    let eval = params.evaluation_clock;
    let last = completed.last();

    // 1) Reevaluate active signals
    let active = store
        .list_active(symbol)
        .map_err(|e| format!("list_active failed: {e}"))?;

    for mut rec in active {
        if is_terminal(rec.lifecycle_state) {
            continue;
        }
        let age = eval.timestamp() - rec.trigger_timestamp.timestamp();
        let mut new_state = rec.lifecycle_state;

        if age > params.signal_max_age_secs {
            new_state = SetupLifecycle::Expired;
        } else if let Some(last_c) = last {
            // Lightweight payload invalidation using stored condition + last close
            if let Ok(hit) = serde_json::from_value::<ScanHit>(rec.payload.clone()) {
                if crate::entry::evaluate_entry(
                    std::slice::from_ref(&hit),
                    completed,
                    &analyze_multi_timeframe(
                        completed,
                        params.bar_minutes,
                        &TimeframeAssignment::default(),
                        eval,
                        None,
                    ),
                    eval,
                    params.signal_max_age_secs,
                )
                .state
                    == EntryState::Invalidated
                    || (hit.setup_state == SetupState::Confirmed
                        && hit.direction == crate::schemas::Direction::Bullish
                        && last_c.close
                            < hit
                                .price_levels
                                .iter()
                                .find(|p| p.name == "or_low" || p.name == "support")
                                .map(|p| p.price)
                                .unwrap_or(f64::NEG_INFINITY))
                {
                    // Prefer dedicated structural check via entry
                    let _ = hit;
                }
            }
            if entry.signal_id.as_ref() == Some(&rec.signal_id)
                && matches!(entry.state, EntryState::Invalidated)
            {
                new_state = SetupLifecycle::Invalidated;
            }
            if entry.signal_id.as_ref() == Some(&rec.signal_id)
                && matches!(entry.state, EntryState::Expired)
            {
                new_state = SetupLifecycle::Expired;
            }
        }

        if new_state != rec.lifecycle_state {
            let from = rec.lifecycle_state;
            // Terminal cannot regress
            if is_terminal(from) {
                continue;
            }
            rec.lifecycle_state = new_state;
            rec.last_evaluation_timestamp = eval;
            let tr = store
                .upsert_signal_atomic(&rec)
                .map_err(|e| format!("upsert failed: {e}"))?;
            if let Some(t) = tr {
                transitions.push(t);
            }
        } else {
            // Touch last evaluation without state change (no event)
            rec.last_evaluation_timestamp = eval;
            let _ = store.touch_evaluation(&rec.signal_id, eval);
        }
        ids.push(rec.signal_id);
    }

    // 2) Upsert new / confirmed hits
    for hit in hits {
        let existing = store
            .get_signal(&hit.signal_id)
            .map_err(|e| format!("get_signal failed: {e}"))?;
        if let Some(ex) = &existing {
            if is_terminal(ex.lifecycle_state) {
                // Do not revive terminal without new signal id
                continue;
            }
        }

        let lifecycle = if matches!(entry.state, EntryState::Confirmed)
            && entry.signal_id.as_ref() == Some(&hit.signal_id)
        {
            if plans.iter().any(|p| p.signal_id == hit.signal_id) {
                SetupLifecycle::PlanReady
            } else {
                SetupLifecycle::ConfirmedResearch
            }
        } else if matches!(entry.state, EntryState::Invalidated)
            && entry.signal_id.as_ref() == Some(&hit.signal_id)
        {
            SetupLifecycle::Invalidated
        } else if matches!(entry.state, EntryState::Expired)
            && entry.signal_id.as_ref() == Some(&hit.signal_id)
        {
            SetupLifecycle::Expired
        } else {
            hit.lifecycle
        };

        let created = existing.as_ref().map(|e| e.created_at).unwrap_or(eval);
        let rec = hit_to_record(hit, lifecycle, eval, created);
        let tr = store
            .upsert_signal_atomic(&rec)
            .map_err(|e| format!("upsert failed: {e}"))?;
        if let Some(t) = tr {
            transitions.push(t);
        }
        ids.push(hit.signal_id.clone());
    }

    ids.sort();
    ids.dedup();
    Ok((ids, transitions))
}
