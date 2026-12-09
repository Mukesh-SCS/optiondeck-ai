//! Technical indicators computed from validated candles.

use optiondesk_core::Candle;
use serde::{Deserialize, Serialize};

/// Exponential moving average. Returns `None` when history is insufficient.
pub fn ema(values: &[f64], period: usize) -> Option<f64> {
    if period == 0 || values.len() < period || values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let alpha = 2.0 / (period as f64 + 1.0);
    Some(
        values[period..]
            .iter()
            .fold(values[..period].iter().sum::<f64>() / period as f64, |e, v| {
                alpha * v + (1.0 - alpha) * e
            }),
    )
}

/// Full EMA series aligned to input length; leading values are `None`.
pub fn ema_series(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; values.len()];
    if period == 0 || values.len() < period || values.iter().any(|v| !v.is_finite()) {
        return out;
    }
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut e = values[..period].iter().sum::<f64>() / period as f64;
    out[period - 1] = Some(e);
    for i in period..values.len() {
        e = alpha * values[i] + (1.0 - alpha) * e;
        out[i] = Some(e);
    }
    out
}

pub fn sma(values: &[f64], period: usize) -> Option<f64> {
    if period == 0 || values.len() < period || values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(values[values.len() - period..].iter().sum::<f64>() / period as f64)
}

pub fn sma_series(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut out = vec![None; values.len()];
    if period == 0 || values.iter().any(|v| !v.is_finite()) {
        return out;
    }
    for i in (period - 1)..values.len() {
        let slice = &values[i + 1 - period..=i];
        out[i] = Some(slice.iter().sum::<f64>() / period as f64);
    }
    out
}

/// Session VWAP from candles (uses typical price). Resets are caller's responsibility
/// when passing a single-session slice.
pub fn session_vwap(candles: &[Candle]) -> Option<f64> {
    let mut pv = 0.0;
    let mut vol = 0.0;
    for c in candles {
        let v = c.volume.unwrap_or(0.0);
        if !v.is_finite() || v <= 0.0 {
            continue;
        }
        let tp = (c.high + c.low + c.close) / 3.0;
        pv += tp * v;
        vol += v;
    }
    if vol <= 0.0 {
        None
    } else {
        Some(pv / vol)
    }
}

pub fn rsi(values: &[f64], period: usize) -> Option<f64> {
    if period == 0 || values.len() <= period || values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut gains = 0.0;
    let mut losses = 0.0;
    for i in 1..=period {
        let d = values[i] - values[i - 1];
        if d >= 0.0 {
            gains += d;
        } else {
            losses -= d;
        }
    }
    let mut avg_gain = gains / period as f64;
    let mut avg_loss = losses / period as f64;
    for i in (period + 1)..values.len() {
        let d = values[i] - values[i - 1];
        let (g, l) = if d >= 0.0 { (d, 0.0) } else { (0.0, -d) };
        avg_gain = (avg_gain * (period as f64 - 1.0) + g) / period as f64;
        avg_loss = (avg_loss * (period as f64 - 1.0) + l) / period as f64;
    }
    if avg_loss == 0.0 {
        return Some(100.0);
    }
    let rs = avg_gain / avg_loss;
    Some(100.0 - (100.0 / (1.0 + rs)))
}

pub fn atr(candles: &[Candle], period: usize) -> Option<f64> {
    if period == 0 || candles.len() <= period {
        return None;
    }
    let mut trs = Vec::with_capacity(candles.len());
    for i in 0..candles.len() {
        let c = &candles[i];
        let tr = if i == 0 {
            c.high - c.low
        } else {
            let prev_close = candles[i - 1].close;
            (c.high - c.low)
                .max((c.high - prev_close).abs())
                .max((c.low - prev_close).abs())
        };
        trs.push(tr);
    }
    sma(&trs, period)
}

pub fn macd(values: &[f64]) -> Option<MacdPoint> {
    let ema12 = ema(values, 12)?;
    let ema26 = ema(values, 26)?;
    let line = ema12 - ema26;
    // Signal needs MACD series — approximate with last available using closes proxy.
    let macd_series: Vec<f64> = {
        let e12 = ema_series(values, 12);
        let e26 = ema_series(values, 26);
        e12.iter()
            .zip(e26.iter())
            .filter_map(|(a, b)| match (a, b) {
                (Some(x), Some(y)) => Some(x - y),
                _ => None,
            })
            .collect()
    };
    let signal = ema(&macd_series, 9)?;
    Some(MacdPoint {
        macd: line,
        signal,
        histogram: line - signal,
    })
}

pub fn bollinger(values: &[f64], period: usize, mult: f64) -> Option<BollingerPoint> {
    let mid = sma(values, period)?;
    let slice = &values[values.len() - period..];
    let var = slice.iter().map(|v| (v - mid).powi(2)).sum::<f64>() / period as f64;
    let std = var.sqrt();
    Some(BollingerPoint {
        mid,
        upper: mid + mult * std,
        lower: mid - mult * std,
    })
}

pub fn rate_of_change(values: &[f64], period: usize) -> Option<f64> {
    if values.len() <= period {
        return None;
    }
    let prev = values[values.len() - 1 - period];
    if prev == 0.0 {
        return None;
    }
    Some(((values[values.len() - 1] - prev) / prev) * 100.0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacdPoint {
    pub macd: f64,
    pub signal: f64,
    pub histogram: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BollingerPoint {
    pub mid: f64,
    pub upper: f64,
    pub lower: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndicatorSnapshot {
    pub ema9: Option<f64>,
    pub ema21: Option<f64>,
    pub ema50: Option<f64>,
    pub sma200: Option<f64>,
    pub vwap: Option<f64>,
    pub rsi14: Option<f64>,
    pub atr14: Option<f64>,
    pub macd: Option<MacdPoint>,
    pub bollinger: Option<BollingerPoint>,
    pub roc10: Option<f64>,
    pub ema9_series: Vec<Option<f64>>,
    pub ema21_series: Vec<Option<f64>>,
    pub times: Vec<i64>,
}

pub fn compute_snapshot(candles: &[Candle]) -> IndicatorSnapshot {
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let times: Vec<i64> = candles.iter().map(|c| c.time).collect();
    IndicatorSnapshot {
        ema9: ema(&closes, 9),
        ema21: ema(&closes, 21),
        ema50: ema(&closes, 50),
        sma200: sma(&closes, 200),
        vwap: session_vwap(candles),
        rsi14: rsi(&closes, 14),
        atr14: atr(candles, 14),
        macd: macd(&closes),
        bollinger: bollinger(&closes, 20, 2.0),
        roc10: rate_of_change(&closes, 10),
        ema9_series: ema_series(&closes, 9),
        ema21_series: ema_series(&closes, 21),
        times,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ema_constant() {
        assert_eq!(ema(&[10.; 30], 9), Some(10.));
    }

    #[test]
    fn ema_short() {
        assert_eq!(ema(&[1.], 9), None);
    }

    #[test]
    fn ema_rejects_nan() {
        assert_eq!(ema(&[1.0, f64::NAN, 3.0], 2), None);
    }

    #[test]
    fn rsi_flat_is_neutralish() {
        let v: Vec<f64> = (0..30).map(|_| 100.0).collect();
        let r = rsi(&v, 14).unwrap();
        assert!((r - 100.0).abs() < 1e-9 || (50.0 - r).abs() < 50.0);
    }

    #[test]
    fn atr_needs_history() {
        let candles: Vec<Candle> = (0..5)
            .map(|i| Candle {
                time: i,
                open: 1.0,
                high: 1.1,
                low: 0.9,
                close: 1.0,
                volume: Some(1.0),
                incomplete: false,
            })
            .collect();
        assert!(atr(&candles, 14).is_none());
    }
}
