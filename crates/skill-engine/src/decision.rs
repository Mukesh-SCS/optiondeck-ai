//! Unified deterministic decision engine.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::entry::{EntryEvaluation, EntryState};
use crate::exit::UnderlyingTradePlan;
use crate::mtf::MultiTimeframeContext;
use crate::regime::{MarketRegime, RegimeReport};
use crate::risk_gate::LiveEligibility;
use crate::scanner::ScanHit;
use crate::schemas::{Direction, DirectionalState, EvidenceItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionSnapshot {
    pub symbol: String,
    pub directional_state: DirectionalState,
    pub live_options_eligibility: String,
    pub market_regime: MarketRegime,
    pub selected_signal_id: Option<String>,
    pub call_setup: Option<ScanHit>,
    pub put_setup: Option<ScanHit>,
    pub entry: Option<EntryEvaluation>,
    pub trade_plan: Option<UnderlyingTradePlan>,
    pub supporting_evidence: Vec<EvidenceItem>,
    pub contradicting_evidence: Vec<EvidenceItem>,
    pub missing_requirements: Vec<String>,
    pub risk_reasons: Vec<String>,
    pub evaluated_at: DateTime<Utc>,
    pub data_timestamp: Option<DateTime<Utc>>,
    pub conflict_explanation: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn evaluate_decision(
    symbol: &str,
    regime: &RegimeReport,
    mtf: &MultiTimeframeContext,
    hits: &[ScanHit],
    entry: &EntryEvaluation,
    plan: Option<&UnderlyingTradePlan>,
    eligibility: &LiveEligibility,
    data_timestamp: Option<DateTime<Utc>>,
    evaluation_clock: DateTime<Utc>,
) -> DecisionSnapshot {
    let mut supporting = Vec::new();
    let mut contradicting = Vec::new();
    let mut missing = mtf.missing.clone();
    supporting.extend(regime.evidence.clone());
    supporting.extend(mtf.evidence.clone());
    supporting.extend(entry.supporting_evidence.clone());
    contradicting.extend(entry.contradicting_evidence.clone());

    let call_setup = hits
        .iter()
        .find(|h| h.direction == Direction::Bullish)
        .cloned();
    let put_setup = hits
        .iter()
        .find(|h| h.direction == Direction::Bearish)
        .cloned();

    let conflict_explanation: Option<String> = if call_setup.is_some() && put_setup.is_some() {
        Some(
            "Bullish and bearish setups both present — not selecting by heuristic score; returning WAIT until conflict resolves"
                .into(),
        )
    } else {
        None
    };

    if let Some(ref c) = conflict_explanation {
        contradicting.push(EvidenceItem {
            text: c.clone(),
            kind: "conflict".into(),
        });
    }

    let directional_state = if !eligibility.pass_research {
        DirectionalState::Blocked
    } else if conflict_explanation.is_some() {
        DirectionalState::Wait
    } else {
        match entry.state {
            EntryState::Confirmed => match entry.direction {
                Some(Direction::Bullish) => DirectionalState::WatchCall,
                Some(Direction::Bearish) => DirectionalState::WatchPut,
                _ => DirectionalState::Wait,
            },
            EntryState::NoSetup
            | EntryState::Developing
            | EntryState::WaitingForConfirmation
            | EntryState::Expired
            | EntryState::Invalidated => DirectionalState::Wait,
        }
    };

    if matches!(regime.regime, MarketRegime::InsufficientData) {
        missing.push("market_regime_data".into());
    }

    DecisionSnapshot {
        symbol: symbol.into(),
        directional_state,
        live_options_eligibility: if eligibility.live_options_ok {
            "ELIGIBLE".into()
        } else {
            "BLOCKED".into()
        },
        market_regime: regime.regime,
        selected_signal_id: if conflict_explanation.is_some() {
            None
        } else {
            entry.signal_id.clone()
        },
        call_setup,
        put_setup,
        entry: Some(entry.clone()),
        trade_plan: plan.cloned(),
        supporting_evidence: supporting,
        contradicting_evidence: contradicting,
        missing_requirements: missing,
        risk_reasons: eligibility.reasons.clone(),
        evaluated_at: evaluation_clock,
        data_timestamp,
        conflict_explanation,
    }
}
