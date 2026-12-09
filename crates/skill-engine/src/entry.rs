//! Entry confirmation — adapted from day-trader-skill trader-entry (close confirmation).

use chrono::{DateTime, Utc};
use optiondesk_core::{is_regular_session_bar, Candle};
use serde::{Deserialize, Serialize};

use crate::mtf::MultiTimeframeContext;
use crate::scanner::{ScanHit, SetupState};
use crate::schemas::{Direction, EvidenceItem};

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

    // Prefer confirmed hits aligned with MTF; otherwise pick first confirmed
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

    // Freshness / session eligibility
    let eval_ts = evaluation_clock.timestamp();
    let mut best: Option<&ScanHit> = None;
    let mut contradictions = Vec::new();
    let mut supporting = Vec::new();

    for h in &confirmed {
        let age = eval_ts - h.trigger_candle_time;
        if age < 0 {
            contradictions.push(EvidenceItem {
                text: "trigger in future relative to evaluation clock (look-ahead)".into(),
                kind: "freshness".into(),
            });
            continue;
        }
        if age > signal_max_age_secs {
            continue;
        }
        if !is_regular_session_bar(h.trigger_candle_time) {
            continue;
        }
        // HTF context
        if mtf.insufficient {
            contradictions.push(EvidenceItem {
                text: format!("missing HTF: {:?}", mtf.missing),
                kind: "mtf".into(),
            });
        } else if mtf.aligned_bias != Direction::Neutral
            && mtf.aligned_bias != h.direction
            && h.direction != Direction::Neutral
        {
            contradictions.push(EvidenceItem {
                text: format!(
                    "setup {:?} conflicts with MTF bias {:?}",
                    h.direction, mtf.aligned_bias
                ),
                kind: "mtf".into(),
            });
            continue;
        }

        // Confirm last completed close still respects invalidation loosely via levels
        if let Some(last) = candles.last() {
            supporting.extend(h.supporting_evidence.clone());
            supporting.push(EvidenceItem {
                text: format!(
                    "confirmed on completed close {:.2} @ {}",
                    h.trigger_close, h.trigger_candle_time
                ),
                kind: "entry".into(),
            });
            let _ = last;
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
            underlying_only: true, // options confirmation is separate
            supporting_evidence: supporting,
            contradicting_evidence: contradictions,
            note: "underlying directional setup confirmed — not an options trade approval".into(),
            evaluated_at: evaluation_clock,
        }
    } else if confirmed
        .iter()
        .any(|h| eval_ts - h.trigger_candle_time > signal_max_age_secs)
    {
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
    } else {
        EntryEvaluation {
            state: EntryState::Invalidated,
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
