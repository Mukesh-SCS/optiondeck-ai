//! Explicit evaluation clocks — never manufacture candle completion by advancing the clock.

use chrono::{DateTime, Utc};
use optiondesk_core::Candle;
use serde::{Deserialize, Serialize};

/// Canonical strategy setup bar size (minutes). Chart UI must not override this.
pub const CANONICAL_SETUP_MINUTES: u32 = 5;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct EvaluationClocks {
    /// Wall clock for live evaluation (Utc::now when live).
    pub wall_clock: DateTime<Utc>,
    /// Explicit evaluation clock (wall for live, pinned for replay/history).
    pub evaluation_clock: DateTime<Utc>,
    /// Provider event / retrieval timestamp when known.
    pub provider_event_at: Option<DateTime<Utc>>,
}

impl EvaluationClocks {
    pub fn live(provider_event_at: Option<DateTime<Utc>>) -> Self {
        let now = Utc::now();
        Self {
            wall_clock: now,
            evaluation_clock: now,
            provider_event_at,
        }
    }

    pub fn historical(evaluation_clock: DateTime<Utc>) -> Self {
        Self {
            wall_clock: Utc::now(),
            evaluation_clock,
            provider_event_at: None,
        }
    }
}

pub fn candle_open_ts(c: &Candle) -> i64 {
    c.time
}

pub fn candle_close_ts(c: &Candle, bar_minutes: u32) -> i64 {
    c.time + (bar_minutes as i64) * 60
}

/// A candle is confirmed complete only when all of these hold relative to `evaluation_clock`.
pub fn is_candle_complete(c: &Candle, bar_minutes: u32, evaluation_clock: DateTime<Utc>) -> bool {
    if c.incomplete {
        return false;
    }
    if !(c.open.is_finite()
        && c.high.is_finite()
        && c.low.is_finite()
        && c.close.is_finite()
        && c.high >= c.low)
    {
        return false;
    }
    let close_ts = candle_close_ts(c, bar_minutes);
    close_ts <= evaluation_clock.timestamp()
}

/// Keep candles that are truly complete; never treat forming bars as done.
pub fn completed_candles_only(
    candles: &[Candle],
    bar_minutes: u32,
    evaluation_clock: DateTime<Utc>,
) -> Vec<Candle> {
    candles
        .iter()
        .filter(|c| is_candle_complete(c, bar_minutes, evaluation_clock))
        .cloned()
        .collect()
}

/// Whether the latest candle in the series is still forming (does not imply older bars are invalid).
pub fn latest_is_forming(
    candles: &[Candle],
    bar_minutes: u32,
    evaluation_clock: DateTime<Utc>,
) -> bool {
    match candles.last() {
        Some(c) => !is_candle_complete(c, bar_minutes, evaluation_clock),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use optiondesk_core::Candle;

    fn c(t: i64, incomplete: bool) -> Candle {
        Candle {
            time: t,
            open: 1.0,
            high: 1.1,
            low: 0.9,
            close: 1.0,
            volume: Some(1.0),
            incomplete,
        }
    }

    #[test]
    fn incomplete_flag_blocks_completion() {
        let eval = DateTime::from_timestamp(400, 0).unwrap();
        assert!(!is_candle_complete(&c(0, true), 5, eval));
        assert!(is_candle_complete(&c(0, false), 5, eval));
    }

    #[test]
    fn clock_not_advanced_past_close() {
        let eval = DateTime::from_timestamp(200, 0).unwrap(); // mid-bar for 5m starting at 0
        assert!(!is_candle_complete(&c(0, false), 5, eval));
        let done = completed_candles_only(&[c(0, false), c(300, false)], 5, eval);
        assert!(done.is_empty());
    }
}
