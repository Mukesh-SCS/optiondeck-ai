//! Entry confirmation — adapted from day-trader-skill trader-entry (close confirmation).

use chrono::{DateTime, Utc};
use optiondesk_core::{is_regular_session_bar, Candle};
use serde::{Deserialize, Serialize};

use crate::mtf::MultiTimeframeContext;
use crate::scanner::{ScanHit, SetupState};
use crate::schemas::{Direction, EvidenceClassification, EvidenceItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EntryState {
    NoSetup,
    Developing,
    WaitingForConfirmation,
    Confirmed,
    Invalidated,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryEvaluation {
    pub state: EntryState,
    pub signal_id: Option<String>,
    pub strategy_id: Option<String>,
    pub direction: Option<Direction>,
    pub underlying_only: bool,
    pub supporting_evidence: Vec<EvidenceItem>,
    pub contradicting_evidence: Vec<EvidenceItem>,
    pub note: String,
    pub evaluated_at: DateTime<Utc>,
}

/// Strategies that require present higher-timeframe context before confirmation.
fn requires_htf(strategy_id: &str) -> bool {
    matches!(
        strategy_id,
        "ema_bullish_pullback"
            | "ema_bearish_pullback"
            | "momentum_continuation"
            | "breakout_retest"
            | "vwap_reclaim"
            | "vwap_rejection"
            | "resistance_breakout"
            | "support_breakout"
            | "opening_range_breakout"
            | "opening_range_breakdown"
            | "failed_breakout"
    )
}

fn structurally_invalidated(hit: &ScanHit, last: &Candle) -> bool {
    // Level-based invalidation against latest completed close
    let close = last.close;
    match hit.direction {
        Direction::Bullish => {
            if let Some(or_low) = hit
                .price_levels
                .iter()
                .find(|p| p.name == "or_low")
                .map(|p| p.price)
            {
                return close < or_low;
            }
            if let Some(sup) = hit
                .price_levels
                .iter()
                .find(|p| p.name == "support" || p.name == "breakout_level" || p.name == "ema21")
                .map(|p| p.price)
            {
                return close < sup;
            }
            if let Some(vwap) = hit
                .price_levels
                .iter()
                .find(|p| p.name == "session_vwap")
                .map(|p| p.price)
            {
                return hit.strategy_id == "vwap_reclaim" && close < vwap;
            }
            false
        }
        Direction::Bearish => {
            if let Some(or_high) = hit
                .price_levels
                .iter()
                .find(|p| p.name == "or_high")
                .map(|p| p.price)
            {
                return close > or_high;
            }
            if let Some(res) = hit
                .price_levels
                .iter()
                .find(|p| {
                    p.name == "resistance" || p.name == "breakdown_level" || p.name == "ema21"
                })
                .map(|p| p.price)
            {
                return close > res;
            }
            if let Some(vwap) = hit
                .price_levels
                .iter()
                .find(|p| p.name == "session_vwap")
                .map(|p| p.price)
            {
                return hit.strategy_id == "vwap_rejection" && close > vwap;
            }
            false
        }
        Direction::Neutral => false,
    }
}

pub fn evaluate_entry(
    hits: &[ScanHit],
    candles: &[Candle],
    mtf: &MultiTimeframeContext,
    evaluation_clock: DateTime<Utc>,
    signal_max_age_secs: i64,
) -> EntryEvaluation {
    if hits.is_empty() {
        return EntryEvaluation {
            state: EntryState::NoSetup,
            signal_id: None,
            strategy_id: None,
            direction: None,
            underlying_only: true,
            supporting_evidence: vec![],
            contradicting_evidence: vec![],
            note: "no scanner hits".into(),
            evaluated_at: evaluation_clock,
        };
    }

    let confirmed: Vec<&ScanHit> = hits
        .iter()
        .filter(|h| h.setup_state == SetupState::Confirmed)
        .collect();

    if confirmed.is_empty() {
        let developing = hits
            .iter()
            .find(|h| matches!(h.setup_state, SetupState::Developing | SetupState::Detected));
        return EntryEvaluation {
            state: if developing.is_some() {
                EntryState::Developing
            } else {
                EntryState::WaitingForConfirmation
            },
            signal_id: developing.map(|h| h.signal_id.clone()),
            strategy_id: developing.map(|h| h.strategy_id.clone()),
            direction: developing.map(|h| h.direction),
            underlying_only: true,
            supporting_evidence: vec![],
            contradicting_evidence: vec![],
            note: "setup not confirmed on completed candle".into(),
            evaluated_at: evaluation_clock,
        };
    }

    let eval_ts = evaluation_clock.timestamp();
    let mut best: Option<&ScanHit> = None;
    let mut contradictions = Vec::new();
    let mut supporting = Vec::new();
    let mut saw_expired = false;
    let mut saw_invalidated = false;

    for h in &confirmed {
        // trigger_candle_time is closing timestamp
        let age = eval_ts - h.trigger_candle_time;
        if age < 0 {
            contradictions.push(EvidenceItem::new(
                "trigger in future relative to evaluation clock (look-ahead)",
                "freshness",
                EvidenceClassification::Contradicting,
            ));
            continue;
        }
        if age > signal_max_age_secs {
            saw_expired = true;
            continue;
        }
        // Session check uses bar open ≈ close - 5m; approximate via close - 300
        let open_approx = h.trigger_candle_time - 300;
        if !is_regular_session_bar(open_approx) && !is_regular_session_bar(h.trigger_candle_time) {
            continue;
        }

        if requires_htf(&h.strategy_id) && mtf.insufficient {
            contradictions.push(EvidenceItem::new(
                format!(
                    "required HTF missing — cannot confirm {}: {:?}",
                    h.strategy_id, mtf.missing
                ),
                "mtf",
                EvidenceClassification::MissingConfirmation,
            ));
            continue;
        }

        if !mtf.insufficient
            && mtf.aligned_bias != Direction::Neutral
            && mtf.aligned_bias != h.direction
            && h.direction != Direction::Neutral
        {
            contradictions.push(EvidenceItem::new(
                format!(
                    "setup {:?} conflicts with MTF bias {:?}",
                    h.direction, mtf.aligned_bias
                ),
                "mtf",
                EvidenceClassification::Contradicting,
            ));
            continue;
        }

        if let Some(last) = candles.last() {
            if structurally_invalidated(h, last) {
                saw_invalidated = true;
                contradictions.push(EvidenceItem::new(
                    format!(
                        "structurally invalidated vs last close {:.2}: {}",
                        last.close, h.invalidation_condition
                    ),
                    "invalidation",
                    EvidenceClassification::Contradicting,
                ));
                continue;
            }
            supporting.extend(h.supporting_evidence.clone());
            supporting.push(EvidenceItem::new(
                format!(
                    "confirmed on completed close {:.2} @ trigger_close_ts={}",
                    h.trigger_close, h.trigger_candle_time
                ),
                "entry",
                EvidenceClassification::Supporting,
            ));
        } else {
            continue;
        }

        best = Some(h);
        break;
    }

    if let Some(h) = best {
        EntryEvaluation {
            state: EntryState::Confirmed,
            signal_id: Some(h.signal_id.clone()),
            strategy_id: Some(h.strategy_id.clone()),
            direction: Some(h.direction),
            underlying_only: true,
            supporting_evidence: supporting,
            contradicting_evidence: contradictions,
            note: "underlying directional setup confirmed — not an options trade approval".into(),
            evaluated_at: evaluation_clock,
        }
    } else if saw_expired && !saw_invalidated {
        EntryEvaluation {
            state: EntryState::Expired,
            signal_id: confirmed.first().map(|h| h.signal_id.clone()),
            strategy_id: confirmed.first().map(|h| h.strategy_id.clone()),
            direction: confirmed.first().map(|h| h.direction),
            underlying_only: true,
            supporting_evidence: vec![],
            contradicting_evidence: contradictions,
            note: "signal expired by age".into(),
            evaluated_at: evaluation_clock,
        }
    } else if saw_invalidated {
        EntryEvaluation {
            state: EntryState::Invalidated,
            signal_id: confirmed.first().map(|h| h.signal_id.clone()),
            strategy_id: confirmed.first().map(|h| h.strategy_id.clone()),
            direction: confirmed.first().map(|h| h.direction),
            underlying_only: true,
            supporting_evidence: vec![],
            contradicting_evidence: contradictions,
            note: "setup invalidated against latest completed candle".into(),
            evaluated_at: evaluation_clock,
        }
    } else {
        EntryEvaluation {
            state: EntryState::WaitingForConfirmation,
            signal_id: None,
            strategy_id: None,
            direction: None,
            underlying_only: true,
            supporting_evidence: vec![],
            contradicting_evidence: contradictions,
            note: "no eligible confirmed setup after filters".into(),
            evaluated_at: evaluation_clock,
        }
    }
}
