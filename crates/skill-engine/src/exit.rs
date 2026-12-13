//! Underlying exit / trade-plan geometry — adapted from day-trader-skill trader-exit concepts.
//! Underlying levels only; never claim options premium equivalence.

use chrono::{DateTime, Duration, Utc};
use optiondesk_core::Candle;
use optiondesk_indicators::atr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::opening_range::{evaluate_opening_range, OpeningRangeConfig};
use crate::scanner::ScanHit;
use crate::schemas::{Direction, EvidenceClassification, EvidenceItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum InvalidationMethod {
    OpeningRange,
    Swing,
    SupportResistance,
    AtrMultiple,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnderlyingTradePlan {
    pub plan_id: String,
    pub signal_id: String,
    pub strategy_id: String,
    pub direction: Direction,
    pub reference_entry_price: f64,
    pub structural_invalidation: f64,
    pub hypothetical_targets: Vec<f64>,
    pub risk_distance: f64,
    pub reward_distance: f64,
    pub reward_to_risk: f64,
    pub trigger_timestamp: DateTime<Utc>,
    pub plan_expiration: DateTime<Utc>,
    pub time_based_exit: String,
    pub supporting_evidence: Vec<EvidenceItem>,
    pub limitations: Vec<String>,
    pub invalidation_method: InvalidationMethod,
}

/// Build an immutable research plan from candles available **at or before** the trigger close.
/// Do not pass post-trigger candles for original geometry.
pub fn build_underlying_plan(
    hit: &ScanHit,
    candles: &[Candle],
    evaluation_clock: DateTime<Utc>,
    preferred: InvalidationMethod,
) -> Option<UnderlyingTradePlan> {
    if hit.direction == Direction::Neutral {
        return None;
    }
    // Freeze geometry on history up to trigger close (no future leakage)
    let asof: Vec<Candle> = candles
        .iter()
        .filter(|c| c.time + 300 <= hit.trigger_candle_time || c.time <= hit.trigger_candle_time)
        .cloned()
        .collect();
    let hist = if asof.is_empty() { candles } else { &asof };

    let entry = hit.trigger_close;
    let (invalidation, method, evidence) = resolve_invalidation(hit, hist, preferred)?;

    // Geometry checks
    let bullish = hit.direction == Direction::Bullish;
    if bullish && invalidation >= entry {
        return None;
    }
    if !bullish && invalidation <= entry {
        return None;
    }

    let risk = (entry - invalidation).abs();
    if risk <= 0.0 || !risk.is_finite() {
        return None;
    }

    let reward_mults = [1.0, 2.0];
    let targets: Vec<f64> = reward_mults
        .iter()
        .map(|m| {
            if bullish {
                entry + risk * m
            } else {
                entry - risk * m
            }
        })
        .collect();
    let reward = (targets.last().copied().unwrap_or(entry) - entry).abs();
    let rr = reward / risk;

    let trigger = DateTime::from_timestamp(hit.trigger_candle_time, 0).unwrap_or(evaluation_clock);
    // Expiration frozen from original trigger — not extended on re-evaluation
    let plan_expiration = trigger + Duration::hours(6);
    let _ = evaluation_clock; // wall/eval used by caller for freshness, not to extend plan

    let plan_id = {
        let raw = format!(
            "{}|{}|{}|{}",
            hit.signal_id, hit.strategy_id, entry, invalidation
        );
        hex::encode(&Sha256::digest(raw.as_bytes())[..12])
    };

    Some(UnderlyingTradePlan {
        plan_id,
        signal_id: hit.signal_id.clone(),
        strategy_id: hit.strategy_id.clone(),
        direction: hit.direction,
        reference_entry_price: entry,
        structural_invalidation: invalidation,
        hypothetical_targets: targets,
        risk_distance: risk,
        reward_distance: reward,
        reward_to_risk: rr,
        trigger_timestamp: trigger,
        plan_expiration,
        time_based_exit: "exit research plan by regular session close or plan_expiration".into(),
        supporting_evidence: evidence,
        limitations: vec![
            "Underlying levels only — not options premium targets".into(),
            "SPY move does not guarantee equivalent options return".into(),
            "Research plan — not a brokerage order".into(),
        ],
        invalidation_method: method,
    })
}

fn resolve_invalidation(
    hit: &ScanHit,
    candles: &[Candle],
    preferred: InvalidationMethod,
) -> Option<(f64, InvalidationMethod, Vec<EvidenceItem>)> {
    let mut evidence = hit.supporting_evidence.clone();
    let entry = hit.trigger_close;
    let bullish = hit.direction == Direction::Bullish;

    // Prefer levels from hit
    let named = |n: &str| {
        hit.price_levels
            .iter()
            .find(|p| p.name == n)
            .map(|p| p.price)
    };

    match preferred {
        InvalidationMethod::OpeningRange => {
            if let (Some(hi), Some(lo)) = (named("or_high"), named("or_low")) {
                let inv = if bullish { lo } else { hi };
                evidence.push(EvidenceItem::new(
                    format!("OR invalidation {inv:.2}"),
                    "exit",
                    EvidenceClassification::Contextual,
                ));
                return Some((inv, InvalidationMethod::OpeningRange, evidence));
            }
            let r = evaluate_opening_range(candles, &OpeningRangeConfig::default());
            if let (Some(hi), Some(lo)) = (r.or_high, r.or_low) {
                let inv = if bullish { lo } else { hi };
                return Some((inv, InvalidationMethod::OpeningRange, evidence));
            }
            resolve_invalidation(hit, candles, InvalidationMethod::Swing)
        }
        InvalidationMethod::SupportResistance => {
            let inv = if bullish {
                named("support")
                    .or_else(|| named("breakout_level"))
                    .or_else(|| named("failed_level"))
            } else {
                named("resistance")
                    .or_else(|| named("breakdown_level"))
                    .or_else(|| named("failed_level"))
            };
            if let Some(v) = inv {
                return Some((v, InvalidationMethod::SupportResistance, evidence));
            }
            resolve_invalidation(hit, candles, InvalidationMethod::Swing)
        }
        InvalidationMethod::Swing => {
            let look = candles.len().saturating_sub(15)..candles.len().saturating_sub(1);
            if look.start >= look.end {
                return resolve_invalidation(hit, candles, InvalidationMethod::AtrMultiple);
            }
            let window = &candles[look];
            let inv = if bullish {
                window.iter().map(|c| c.low).fold(f64::INFINITY, f64::min)
            } else {
                window
                    .iter()
                    .map(|c| c.high)
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            if !inv.is_finite() {
                return resolve_invalidation(hit, candles, InvalidationMethod::AtrMultiple);
            }
            evidence.push(EvidenceItem::new(
                format!("swing invalidation {inv:.2}"),
                "exit",
                EvidenceClassification::Contextual,
            ));
            Some((inv, InvalidationMethod::Swing, evidence))
        }
        InvalidationMethod::AtrMultiple => {
            let a = atr(candles, 14).unwrap_or(entry * 0.002);
            let inv = if bullish {
                entry - 1.5 * a
            } else {
                entry + 1.5 * a
            };
            evidence.push(EvidenceItem::new(
                format!("ATR(14)={a:.2}; 1.5x invalidation {inv:.2}"),
                "exit",
                EvidenceClassification::Contextual,
            ));
            Some((inv, InvalidationMethod::AtrMultiple, evidence))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::SetupState;
    use crate::schemas::SetupLifecycle;
    use optiondesk_core::DataState;

    fn hit(dir: Direction, entry: f64, or_high: f64, or_low: f64) -> ScanHit {
        ScanHit {
            strategy_id: "opening_range_breakout".into(),
            strategy_version: "1.0.0".into(),
            symbol: "SPY".into(),
            trading_session: "2024-01-02".into(),
            direction: dir,
            setup_state: SetupState::Confirmed,
            lifecycle: SetupLifecycle::ConfirmedResearch,
            trigger_candle_time: 1_700_000_000,
            trigger_close: entry,
            supporting_evidence: vec![],
            contradicting_evidence: vec![],
            price_levels: vec![
                crate::schemas::PriceLevel {
                    name: "or_high".into(),
                    price: or_high,
                },
                crate::schemas::PriceLevel {
                    name: "or_low".into(),
                    price: or_low,
                },
            ],
            volume_confirmed: Some(true),
            data_provenance: DataState::Delayed,
            invalidation_condition: String::new(),
            expiration_condition: String::new(),
            signal_id: "abc".into(),
        }
    }

    #[test]
    fn bullish_invalidation_below_entry() {
        let h = hit(Direction::Bullish, 100.0, 99.5, 98.0);
        let plan =
            build_underlying_plan(&h, &[], Utc::now(), InvalidationMethod::OpeningRange).unwrap();
        assert!(plan.structural_invalidation < plan.reference_entry_price);
        assert!(plan.hypothetical_targets[0] > plan.reference_entry_price);
    }

    #[test]
    fn bearish_invalidation_above_entry() {
        let h = hit(Direction::Bearish, 100.0, 102.0, 99.0);
        // Force strategy breakdown semantics with OR method
        let mut h = h;
        h.strategy_id = "opening_range_breakdown".into();
        let plan =
            build_underlying_plan(&h, &[], Utc::now(), InvalidationMethod::OpeningRange).unwrap();
        assert!(plan.structural_invalidation > plan.reference_entry_price);
        assert!(plan.hypothetical_targets[0] < plan.reference_entry_price);
    }
}
