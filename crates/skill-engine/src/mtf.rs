//! Canonical multi-timeframe pipeline. Chart UI timeframe does not drive strategy TF.

use chrono::{DateTime, Utc};
use optiondesk_core::Candle;
use optiondesk_indicators::ema;
use serde::{Deserialize, Serialize};

use crate::regime::{classify_regime_detailed, MarketRegime, RegimeReport};
use crate::schemas::{Direction, EvidenceItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeframeAssignment {
    pub context_tf_minutes: u32,
    pub trend_tf_minutes: u32,
    pub setup_tf_minutes: u32,
    pub entry_tf_minutes: Option<u32>,
}

impl Default for TimeframeAssignment {
    fn default() -> Self {
        Self {
            context_tf_minutes: 60,
            trend_tf_minutes: 15,
            setup_tf_minutes: 5,
            entry_tf_minutes: Some(1),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TfSlice {
    pub minutes: u32,
    pub candle_count: usize,
    pub last_completed_time: Option<i64>,
    pub direction_bias: Direction,
    pub regime: MarketRegime,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiTimeframeContext {
    pub assignment: TimeframeAssignment,
    pub evaluated_at: DateTime<Utc>,
    pub hour: Option<TfSlice>,
    pub m15: Option<TfSlice>,
    pub m5: Option<TfSlice>,
    pub m1: Option<TfSlice>,
    pub aligned_bias: Direction,
    pub insufficient: bool,
    pub missing: Vec<String>,
    pub evidence: Vec<EvidenceItem>,
}

/// Aggregate lower-TF candles into higher TF without look-ahead:
/// a higher-TF bar is only included when its period end <= evaluation_clock
/// and all constituent lower bars are available.
pub fn aggregate_completed(
    base: &[Candle],
    base_minutes: u32,
    target_minutes: u32,
    evaluation_clock: DateTime<Utc>,
) -> Vec<Candle> {
    if base.is_empty()
        || target_minutes < base_minutes
        || !target_minutes.is_multiple_of(base_minutes)
    {
        return vec![];
    }
    let ratio = (target_minutes / base_minutes) as usize;
    let bar_secs = (target_minutes as i64) * 60;
    let eval = evaluation_clock.timestamp();
    let mut out = Vec::new();
    let mut i = 0;
    while i + ratio <= base.len() {
        let chunk = &base[i..i + ratio];
        let open_t = chunk[0].time;
        // Align to target boundary when possible
        let period_end = open_t + bar_secs;
        if period_end > eval {
            break;
        }
        // No look-ahead: require last base bar in chunk to be complete
        let last_base_end = chunk[ratio - 1].time + (base_minutes as i64) * 60;
        if last_base_end > eval {
            break;
        }
        let vol_sum: f64 = chunk.iter().filter_map(|c| c.volume).sum();
        out.push(Candle {
            time: open_t,
            open: chunk[0].open,
            high: chunk
                .iter()
                .map(|c| c.high)
                .fold(f64::NEG_INFINITY, f64::max),
            low: chunk.iter().map(|c| c.low).fold(f64::INFINITY, f64::min),
            close: chunk[ratio - 1].close,
            volume: Some(vol_sum),
            incomplete: false,
        });
        i += ratio;
    }
    out
}

fn slice_from(candles: &[Candle], minutes: u32) -> TfSlice {
    if candles.len() < 5 {
        return TfSlice {
            minutes,
            candle_count: candles.len(),
            last_completed_time: candles.last().map(|c| c.time),
            direction_bias: Direction::Neutral,
            regime: MarketRegime::InsufficientData,
            note: "insufficient bars".into(),
        };
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let e9 = ema(&closes, 9);
    let e21 = ema(&closes, 21.min(closes.len().saturating_sub(1).max(2)));
    let bias = match (e9, e21) {
        (Some(a), Some(b)) if a > b * 1.0005 => Direction::Bullish,
        (Some(a), Some(b)) if a < b * 0.9995 => Direction::Bearish,
        _ => Direction::Neutral,
    };
    let RegimeReport { regime, .. } = classify_regime_detailed(candles);
    TfSlice {
        minutes,
        candle_count: candles.len(),
        last_completed_time: candles.last().map(|c| c.time),
        direction_bias: bias,
        regime,
        note: format!("bias={bias:?} regime={regime:?}"),
    }
}

pub fn analyze_multi_timeframe(
    setup_candles: &[Candle],
    setup_bar_minutes: u32,
    assignment: &TimeframeAssignment,
    evaluation_clock: DateTime<Utc>,
    optional_m1: Option<&[Candle]>,
) -> MultiTimeframeContext {
    let mut missing = Vec::new();
    let mut evidence = Vec::new();

    // Setup TF: use provided candles filtered complete
    let setup =
        crate::scanner::completed_candles_only(setup_candles, setup_bar_minutes, evaluation_clock);
    let m5 = if setup.len() >= 10 {
        Some(slice_from(&setup, assignment.setup_tf_minutes))
    } else {
        missing.push(format!(
            "{}m setup data insufficient ({})",
            assignment.setup_tf_minutes,
            setup.len()
        ));
        None
    };

    let m15_bars = aggregate_completed(
        &setup,
        setup_bar_minutes,
        assignment.trend_tf_minutes,
        evaluation_clock,
    );
    let m15 = if m15_bars.len() >= 8 {
        Some(slice_from(&m15_bars, assignment.trend_tf_minutes))
    } else {
        missing.push(format!(
            "{}m trend aggregated bars insufficient ({})",
            assignment.trend_tf_minutes,
            m15_bars.len()
        ));
        None
    };

    let h_bars = aggregate_completed(
        &setup,
        setup_bar_minutes,
        assignment.context_tf_minutes,
        evaluation_clock,
    );
    let hour = if h_bars.len() >= 5 {
        Some(slice_from(&h_bars, assignment.context_tf_minutes))
    } else {
        missing.push(format!(
            "{}m context aggregated bars insufficient ({})",
            assignment.context_tf_minutes,
            h_bars.len()
        ));
        None
    };

    let m1 = if let Some(raw) = optional_m1 {
        let done = crate::scanner::completed_candles_only(raw, 1, evaluation_clock);
        if done.len() >= 5 {
            Some(slice_from(&done, 1))
        } else {
            None
        }
    } else {
        None
    };

    let biases: Vec<Direction> = [hour.as_ref(), m15.as_ref(), m5.as_ref()]
        .into_iter()
        .flatten()
        .map(|s| s.direction_bias)
        .collect();

    let aligned_bias = if biases.iter().all(|b| *b == Direction::Bullish) && !biases.is_empty() {
        evidence.push(EvidenceItem {
            text: "1h/15m/5m biases aligned bullish".into(),
            kind: "mtf".into(),
        });
        Direction::Bullish
    } else if biases.iter().all(|b| *b == Direction::Bearish) && !biases.is_empty() {
        evidence.push(EvidenceItem {
            text: "1h/15m/5m biases aligned bearish".into(),
            kind: "mtf".into(),
        });
        Direction::Bearish
    } else {
        evidence.push(EvidenceItem {
            text: "multi-timeframe biases conflict or incomplete".into(),
            kind: "mtf".into(),
        });
        Direction::Neutral
    };

    let insufficient = m5.is_none() || m15.is_none();

    MultiTimeframeContext {
        assignment: assignment.clone(),
        evaluated_at: evaluation_clock,
        hour,
        m15,
        m5,
        m1,
        aligned_bias,
        insufficient,
        missing,
        evidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_lookahead_in_aggregation() {
        let mut candles = Vec::new();
        // 12 five-minute bars starting at t=0
        for i in 0..12 {
            candles.push(Candle {
                time: i * 300,
                open: 100.0,
                high: 101.0,
                low: 99.0,
                close: 100.0 + i as f64 * 0.1,
                volume: Some(1000.0),
                incomplete: false,
            });
        }
        // Eval mid-way through last incomplete 15m bucket
        let eval = DateTime::from_timestamp(12 * 300 - 60, 0).unwrap();
        let agg = aggregate_completed(&candles, 5, 15, eval);
        // 12 bars = 4 complete 15m groups only if period_end <= eval
        // group3 ends at 12*300=3600; eval=3540 → only 3 groups
        assert_eq!(agg.len(), 3);
    }
}
