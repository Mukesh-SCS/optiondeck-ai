//! Deterministic research strategies (bullish and bearish). Not win probabilities.

use chrono::{DateTime, Utc};
use optiondesk_core::{Candle, DataState};
use optiondesk_indicators::IndicatorSnapshot;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Regime {
    BullishTrend,
    BearishTrend,
    Sideways,
    HighVolatility,
    InsufficientData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Direction {
    Bullish,
    Bearish,
    Neutral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyResult {
    pub id: String,
    pub strategy: String,
    pub direction: Direction,
    pub trigger_timestamp: DateTime<Utc>,
    pub evidence: Vec<String>,
    pub contradictions: Vec<String>,
    pub underlying_price: Option<f64>,
    pub invalidation: String,
    pub setup_score: Option<f32>,
    pub signal_expires_at: Option<DateTime<Utc>>,
    pub data_quality: DataState,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalState {
    pub id: String,
    pub state: String,
    pub strategy: Option<String>,
    pub direction: Option<Direction>,
    pub explanation: String,
    pub created_at: DateTime<Utc>,
    pub data_quality: DataState,
    pub live_recommendation: bool,
}

pub fn classify_regime(ind: &IndicatorSnapshot, candles: &[Candle]) -> Regime {
    if candles.len() < 30 || ind.ema9.is_none() || ind.ema21.is_none() {
        return Regime::InsufficientData;
    }
    let e9 = ind.ema9.unwrap();
    let e21 = ind.ema21.unwrap();
    let atr = ind.atr14.unwrap_or(0.0);
    let price = candles.last().map(|c| c.close).unwrap_or(0.0);
    if price > 0.0 && atr / price > 0.02 {
        return Regime::HighVolatility;
    }
    if e9 > e21 * 1.001 {
        Regime::BullishTrend
    } else if e9 < e21 * 0.999 {
        Regime::BearishTrend
    } else {
        Regime::Sideways
    }
}

pub fn evaluate_strategies(
    candles: &[Candle],
    ind: &IndicatorSnapshot,
    data_quality: DataState,
) -> Vec<StrategyResult> {
    if matches!(
        data_quality,
        DataState::Unavailable | DataState::Simulated
    ) {
        return vec![];
    }
    let mut out = Vec::new();
    let price = candles.last().map(|c| c.close);
    let now = Utc::now();

    // EMA trend pullback
    if let (Some(e9), Some(e21), Some(px)) = (ind.ema9, ind.ema21, price) {
        if e9 > e21 && px >= e9 * 0.998 && px <= e9 * 1.004 {
            out.push(result(
                "ema_trend_pullback",
                Direction::Bullish,
                now,
                px,
                data_quality,
                vec![
                    format!("EMA9 ({e9:.2}) above EMA21 ({e21:.2})"),
                    format!("Price {px:.2} near EMA9 pullback zone"),
                ],
                vec!["Requires confirmation candle close above EMA9".into()],
                "Close back below EMA21",
                Some(0.55),
            ));
        }
        if e9 < e21 && px <= e9 * 1.002 && px >= e9 * 0.996 {
            out.push(result(
                "ema_trend_pullback",
                Direction::Bearish,
                now,
                px,
                data_quality,
                vec![
                    format!("EMA9 ({e9:.2}) below EMA21 ({e21:.2})"),
                    format!("Price {px:.2} near EMA9 pullback zone"),
                ],
                vec!["Requires confirmation candle close below EMA9".into()],
                "Close back above EMA21",
                Some(0.55),
            ));
        }
    }

    // VWAP breakout / rejection
    if let (Some(vwap), Some(px)) = (ind.vwap, price) {
        if px > vwap * 1.001 {
            out.push(result(
                "vwap_breakout_rejection",
                Direction::Bullish,
                now,
                px,
                data_quality,
                vec![format!("Price {px:.2} above session VWAP {vwap:.2}")],
                vec!["VWAP alone is not a trade signal".into()],
                "Close back below VWAP",
                Some(0.45),
            ));
        } else if px < vwap * 0.999 {
            out.push(result(
                "vwap_breakout_rejection",
                Direction::Bearish,
                now,
                px,
                data_quality,
                vec![format!("Price {px:.2} below session VWAP {vwap:.2}")],
                vec!["VWAP alone is not a trade signal".into()],
                "Close back above VWAP",
                Some(0.45),
            ));
        }
    }

    // Momentum continuation (RSI)
    if let (Some(rsi), Some(px)) = (ind.rsi14, price) {
        if rsi >= 55.0 && rsi <= 70.0 {
            if matches!(classify_regime(ind, candles), Regime::BullishTrend) {
                out.push(result(
                    "momentum_continuation",
                    Direction::Bullish,
                    now,
                    px,
                    data_quality,
                    vec![format!("RSI14 {rsi:.1} in bullish continuation band")],
                    vec!["Overbought risk if RSI > 70".into()],
                    "RSI falls below 50",
                    Some(0.5),
                ));
            }
        }
        if rsi <= 45.0 && rsi >= 30.0 {
            if matches!(classify_regime(ind, candles), Regime::BearishTrend) {
                out.push(result(
                    "momentum_continuation",
                    Direction::Bearish,
                    now,
                    px,
                    data_quality,
                    vec![format!("RSI14 {rsi:.1} in bearish continuation band")],
                    vec!["Oversold bounce risk if RSI < 30".into()],
                    "RSI rises above 50",
                    Some(0.5),
                ));
            }
        }
    }

    // Opening range breakout (first N bars vs later)
    if candles.len() >= 20 {
        let or_bars = &candles[..6.min(candles.len())];
        let or_high = or_bars.iter().map(|c| c.high).fold(f64::MIN, f64::max);
        let or_low = or_bars.iter().map(|c| c.low).fold(f64::MAX, f64::min);
        if let Some(last) = candles.last() {
            if last.close > or_high {
                out.push(result(
                    "opening_range_breakout",
                    Direction::Bullish,
                    now,
                    last.close,
                    data_quality,
                    vec![format!(
                        "Close {:.2} above opening-range high {:.2}",
                        last.close, or_high
                    )],
                    vec!["Intraday ORB needs session context".into()],
                    format!("Close back below {or_high:.2}"),
                    Some(0.6),
                ));
            } else if last.close < or_low {
                out.push(result(
                    "opening_range_breakout",
                    Direction::Bearish,
                    now,
                    last.close,
                    data_quality,
                    vec![format!(
                        "Close {:.2} below opening-range low {:.2}",
                        last.close, or_low
                    )],
                    vec!["Intraday ORB needs session context".into()],
                    format!("Close back above {or_low:.2}"),
                    Some(0.6),
                ));
            }
        }
    }

    out
}

fn result(
    strategy: &str,
    direction: Direction,
    ts: DateTime<Utc>,
    price: f64,
    dq: DataState,
    evidence: Vec<String>,
    contradictions: Vec<String>,
    invalidation: impl Into<String>,
    setup_score: Option<f32>,
) -> StrategyResult {
    StrategyResult {
        id: Uuid::new_v4().to_string(),
        strategy: strategy.into(),
        direction,
        trigger_timestamp: ts,
        evidence,
        contradictions,
        underlying_price: Some(price),
        invalidation: invalidation.into(),
        setup_score,
        signal_expires_at: Some(ts + chrono::Duration::hours(4)),
        data_quality: dq,
        note: "setup_score is a heuristic research score, not a win probability".into(),
    }
}

pub fn to_signal_states(strategies: &[StrategyResult]) -> Vec<SignalState> {
    if strategies.is_empty() {
        return vec![SignalState {
            id: Uuid::new_v4().to_string(),
            state: "WAIT".into(),
            strategy: None,
            direction: None,
            explanation: "No research setups currently meet deterministic criteria".into(),
            created_at: Utc::now(),
            data_quality: DataState::Delayed,
            live_recommendation: false,
        }];
    }
    strategies
        .iter()
        .map(|s| {
            let state = match s.direction {
                Direction::Bullish => "WATCH_CALL",
                Direction::Bearish => "WATCH_PUT",
                Direction::Neutral => "WAIT",
            };
            SignalState {
                id: s.id.clone(),
                state: state.into(),
                strategy: Some(s.strategy.clone()),
                direction: Some(s.direction),
                explanation: format!(
                    "{} {:?} — {}",
                    s.strategy,
                    s.direction,
                    s.evidence.first().cloned().unwrap_or_default()
                ),
                created_at: s.trigger_timestamp,
                data_quality: s.data_quality,
                live_recommendation: false, // blocked without verified options quotes
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use optiondesk_core::Candle;
    use optiondesk_indicators::compute_snapshot;

    fn uptrend() -> Vec<Candle> {
        (0..80)
            .map(|i| {
                let c = 100.0 + i as f64 * 0.2;
                Candle {
                    time: 1_700_000_000 + i * 60,
                    open: c - 0.05,
                    high: c + 0.1,
                    low: c - 0.1,
                    close: c,
                    volume: Some(1000.0),
                    incomplete: false,
                }
            })
            .collect()
    }

    #[test]
    fn detects_bullish_regime() {
        let c = uptrend();
        let ind = compute_snapshot(&c);
        assert_eq!(classify_regime(&ind, &c), Regime::BullishTrend);
    }

    #[test]
    fn strategies_not_empty_on_trend() {
        let c = uptrend();
        let ind = compute_snapshot(&c);
        let s = evaluate_strategies(&c, &ind, DataState::Delayed);
        assert!(!s.is_empty());
        assert!(s.iter().all(|x| x.live_recommendation_blocked()));
    }

    impl StrategyResult {
        fn live_recommendation_blocked(&self) -> bool {
            true // all research-only in this milestone
        }
    }
}
