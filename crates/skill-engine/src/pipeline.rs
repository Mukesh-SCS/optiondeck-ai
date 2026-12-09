//! End-to-end research pipeline used by the server.

use chrono::{DateTime, Utc};
use optiondesk_core::{Candle, DataState, MarketSession};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::decision::{evaluate_decision, DecisionSnapshot};
use crate::entry::{evaluate_entry, EntryEvaluation};
use crate::exit::{build_underlying_plan, InvalidationMethod, UnderlyingTradePlan};
use crate::mtf::{analyze_multi_timeframe, MultiTimeframeContext, TimeframeAssignment};
use crate::regime::{classify_regime_detailed, RegimeReport};
use crate::risk_gate::{evaluate_live_eligibility, LiveEligibility, RiskInputs};
use crate::scanner::{completed_candles_only, scan_market, ScanHit, ScanResult, ScannerConfig};
use crate::schemas::SetupLifecycle;
use crate::signals::{SignalRecord, SignalStore};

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
}

#[derive(Debug, Clone)]
pub struct PipelineParams {
    pub symbol: String,
    pub bar_minutes: u32,
    pub evaluation_clock: DateTime<Utc>,
    pub data_state: DataState,
    pub session: MarketSession,
    pub quote_age_secs: Option<i64>,
    pub options_quotes_verified: bool,
    pub signal_max_age_secs: i64,
}

pub fn run_pipeline(
    candles: &[Candle],
    params: &PipelineParams,
    store: Option<&SignalStore>,
) -> PipelineOutput {
    let cfg = ScannerConfig {
        symbol: params.symbol.clone(),
        or_minutes: 15,
        bar_minutes: params.bar_minutes,
        volume_confirm_lookback: Some(20),
    };

    let completed = completed_candles_only(candles, params.bar_minutes, params.evaluation_clock);
    let candle_complete = completed.len() == candles.iter().filter(|c| !c.incomplete).count()
        || candles.last().map(|c| !c.incomplete).unwrap_or(true);

    let scan = scan_market(&completed, &cfg, params.data_state, params.evaluation_clock);
    let regime = classify_regime_detailed(&completed);
    let mtf = analyze_multi_timeframe(
        &completed,
        params.bar_minutes,
        &TimeframeAssignment::default(),
        params.evaluation_clock,
        None,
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
        candle_complete: candles
            .last()
            .map(|c| !c.incomplete)
            .unwrap_or(candle_complete),
        quote_age_secs: params.quote_age_secs,
        max_quote_age_secs: 120,
        data_state: params.data_state,
        options_quotes_verified: params.options_quotes_verified,
        contract_liquid: false,
        premium: None,
        max_position_notional: Decimal::from(10_000),
        current_exposure: Decimal::ZERO,
        signal_expired: matches!(entry.state, crate::entry::EntryState::Expired),
        duplicate_position: false,
        trading_restricted: false,
        evaluation_clock: params.evaluation_clock,
    });

    let mut plans = Vec::new();
    let selected_hit: Option<&ScanHit> = scan
        .hits
        .iter()
        .find(|h| entry.signal_id.as_ref() == Some(&h.signal_id));
    if let Some(h) = selected_hit {
        let method = if h.strategy_id.contains("opening_range") {
            InvalidationMethod::OpeningRange
        } else if h.strategy_id.contains("support") || h.strategy_id.contains("resistance") {
            InvalidationMethod::SupportResistance
        } else {
            InvalidationMethod::Swing
        };
        if let Some(plan) = build_underlying_plan(h, &completed, params.evaluation_clock, method) {
            plans.push(plan);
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
    if let Some(store) = store {
        for hit in &scan.hits {
            let rec = SignalRecord {
                signal_id: hit.signal_id.clone(),
                created_at: params.evaluation_clock,
                trigger_timestamp: DateTime::from_timestamp(hit.trigger_candle_time, 0)
                    .unwrap_or(params.evaluation_clock),
                last_evaluation_timestamp: params.evaluation_clock,
                session_id: hit.trading_session.clone(),
                strategy_id: hit.strategy_id.clone(),
                strategy_version: hit.strategy_version.clone(),
                direction: format!("{:?}", hit.direction),
                lifecycle_state: if matches!(entry.state, crate::entry::EntryState::Confirmed)
                    && entry.signal_id.as_ref() == Some(&hit.signal_id)
                    && !plans.is_empty()
                {
                    SetupLifecycle::PlanReady
                } else {
                    hit.lifecycle
                },
                supporting_evidence: serde_json::to_value(&hit.supporting_evidence)
                    .unwrap_or_default(),
                contradicting_evidence: serde_json::to_value(&hit.contradicting_evidence)
                    .unwrap_or_default(),
                invalidation_condition: hit.invalidation_condition.clone(),
                expiration_condition: hit.expiration_condition.clone(),
                data_quality_status: format!("{:?}", hit.data_provenance),
                symbol: hit.symbol.clone(),
                payload: serde_json::to_value(hit).unwrap_or_default(),
            };
            let _ = store.upsert_signal(&rec);
            persisted.push(hit.signal_id.clone());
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
    }
}
