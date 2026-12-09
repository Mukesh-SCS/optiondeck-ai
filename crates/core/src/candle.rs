use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{CoreError, Result};

/// OHLCV bar. `time` is the bar open timestamp in UTC unix seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candle {
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    #[serde(default)]
    pub volume: Option<f64>,
    /// True while the bar is still forming for the current interval.
    #[serde(default)]
    pub incomplete: bool,
}

impl Candle {
    pub fn validate(&self) -> Result<()> {
        if !(self.open.is_finite()
            && self.high.is_finite()
            && self.low.is_finite()
            && self.close.is_finite())
        {
            return Err(CoreError::InvalidCandle("non-finite OHLC".into()));
        }
        if self.high < self.open.max(self.close) || self.low > self.open.min(self.close) {
            return Err(CoreError::InvalidCandle(format!(
                "inconsistent OHLC at t={}",
                self.time
            )));
        }
        if self.high < self.low {
            return Err(CoreError::InvalidCandle("high < low".into()));
        }
        if let Some(v) = self.volume {
            if !v.is_finite() || v < 0.0 {
                return Err(CoreError::InvalidCandle("invalid volume".into()));
            }
        }
        Ok(())
    }

    pub fn open_time_utc(&self) -> Option<DateTime<Utc>> {
        DateTime::from_timestamp(self.time, 0)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CandleSeries {
    pub symbol: String,
    pub timeframe: String,
    pub candles: Vec<Candle>,
}

impl CandleSeries {
    pub fn new(
        symbol: impl Into<String>,
        timeframe: impl Into<String>,
        candles: Vec<Candle>,
    ) -> Self {
        Self {
            symbol: symbol.into(),
            timeframe: timeframe.into(),
            candles,
        }
    }

    /// Sort ascending by time, drop exact-time duplicates (keep last), drop invalid bars.
    pub fn sanitize(mut self) -> Self {
        self.candles.retain(|c| c.validate().is_ok());
        self.candles.sort_by_key(|c| c.time);
        let mut deduped: Vec<Candle> = Vec::with_capacity(self.candles.len());
        for c in self.candles.drain(..) {
            if let Some(last) = deduped.last_mut() {
                if last.time == c.time {
                    *last = c;
                    continue;
                }
            }
            deduped.push(c);
        }
        self.candles = deduped;
        self
    }

    pub fn closes(&self) -> Vec<f64> {
        self.candles.iter().map(|c| c.close).collect()
    }

    pub fn last(&self) -> Option<&Candle> {
        self.candles.last()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_sorts_and_dedups() {
        let series = CandleSeries::new(
            "SPY",
            "1m",
            vec![
                Candle {
                    time: 2,
                    open: 1.0,
                    high: 1.2,
                    low: 0.9,
                    close: 1.1,
                    volume: Some(10.0),
                    incomplete: false,
                },
                Candle {
                    time: 1,
                    open: 1.0,
                    high: 1.1,
                    low: 0.9,
                    close: 1.0,
                    volume: Some(5.0),
                    incomplete: false,
                },
                Candle {
                    time: 2,
                    open: 1.1,
                    high: 1.3,
                    low: 1.0,
                    close: 1.2,
                    volume: Some(12.0),
                    incomplete: true,
                },
            ],
        )
        .sanitize();
        assert_eq!(series.candles.len(), 2);
        assert_eq!(series.candles[0].time, 1);
        assert_eq!(series.candles[1].close, 1.2);
        assert!(series.candles[1].incomplete);
    }

    #[test]
    fn rejects_bad_ohlc() {
        let bad = Candle {
            time: 1,
            open: 10.0,
            high: 9.0,
            low: 8.0,
            close: 9.5,
            volume: None,
            incomplete: false,
        };
        assert!(bad.validate().is_err());
    }
}
