#![allow(dead_code)]
//! Deterministic research strategies (bullish and bearish). Not win probabilities.

use chrono::{DateTime, Utc};
use optiondesk_core::{Candle, DataState};
use optiondesk_indicators::IndicatorSnapshot;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::opening_range::{
    evaluate_opening_range, OpeningRangeConfig, OrbDirection, OrbLifecycle,
};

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
    pub lifecycle: Option<String>,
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

fn clock_from_candles(candles: &[Candle]) -> DateTime<Utc> {
    candles
        .last()
        .and_then(|c| DateTime::from_timestamp(c.time, 0))
        .unwrap_or_else(Utc::now)
}

fn stable_id(strategy: &str, direction: Direction, trigger: DateTime<Utc>, symbol: &str) -> String {
    // Deterministic-ish ID from components (still UUID namespace style via hash bytes)
    let raw = format!("{symbol}|{strategy}|{direction:?}|{}", trigger.timestamp());
    let mut bytes = [0u8; 16];
    for (i, b) in raw.as_bytes().iter().enumerate() {
        bytes[i % 16] ^= *b;
    }
    Uuid::from_bytes(bytes).to_string()
}

pub fn evaluate_strategies(
    candles: &[Candle],
    ind: &IndicatorSnapshot,
    data_quality: DataState,
) -> Vec<StrategyResult> {
    evaluate_strategies_with_config(
        candles,
        ind,
        data_quality,
        &OpeningRangeConfig::default(),
        "SPY",
    )
}

pub fn evaluate_strategies_with_config(
    candles: &[Candle],
    ind: &IndicatorSnapshot,
    data_quality: DataState,
    orb_cfg: &OpeningRangeConfig,
    symbol: &str,
) -> Vec<StrategyResult> {
    if matches!(data_quality, DataState::Unavailable | DataState::Simulated) {
        return vec![];
    }
    let mut out = Vec::new();
    let price = candles.last().map(|c| c.close);
    let now = clock_from_candles(candles);

    // EMA trend pullback — developing condition, not a confirmed breakout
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
                    format!("Price {px:.2} near EMA9 pullback zone (observed condition)"),
                ],
                vec!["Requires confirmation candle close above EMA9".into()],
                "Close back below EMA21",
                Some(0.55),
                Some("DETECTED"),
                symbol,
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
                    format!("Price {px:.2} near EMA9 pullback zone (observed condition)"),
                ],
                vec!["Requires confirmation candle close below EMA9".into()],
                "Close back above EMA21",
                Some(0.55),
                Some("DETECTED"),
                symbol,
            ));
        }
    }

    // VWAP reclaim / rejection using session-correct VWAP
    if let (Some(vwap), Some(px)) = (ind.vwap, price) {
        if px > vwap * 1.001 {
            out.push(result(
                "vwap_reclaim",
                Direction::Bullish,
                now,
                px,
                data_quality,
                vec![format!(
                    "Price {px:.2} above session VWAP {vwap:.2} (session-reset)"
                )],
                vec!["Position vs VWAP is a condition, not a confirmed breakout".into()],
                "Close back below VWAP",
                Some(0.45),
                Some("DETECTED"),
                symbol,
            ));
        } else if px < vwap * 0.999 {
            out.push(result(
                "vwap_rejection",
                Direction::Bearish,
                now,
                px,
                data_quality,
                vec![format!(
                    "Price {px:.2} below session VWAP {vwap:.2} (session-reset)"
                )],
                vec!["Position vs VWAP is a condition, not a confirmed breakout".into()],
                "Close back above VWAP",
                Some(0.45),
                Some("DETECTED"),
                symbol,
            ));
        }
    }

    // Session-aware opening range (execution TF = orb_cfg.bar_minutes)
    let orb = evaluate_opening_range(candles, orb_cfg);
    if matches!(
        orb.lifecycle,
        OrbLifecycle::Triggered | OrbLifecycle::AlreadyTriggered
    ) {
        if let (Some(dir), Some(ts), Some(px)) =
            (orb.direction, orb.trigger_timestamp, orb.trigger_close)
        {
            let direction = match dir {
                OrbDirection::Bullish => Direction::Bullish,
                OrbDirection::Bearish => Direction::Bearish,
            };
            let life = match orb.lifecycle {
                OrbLifecycle::Triggered => "CONFIRMED_RESEARCH",
                OrbLifecycle::AlreadyTriggered => "CONFIRMED_RESEARCH",
                _ => "WATCHING",
            };
            let inv = match dir {
                OrbDirection::Bullish => {
                    format!("Close back below OR high {:.2}", orb.or_high.unwrap_or(px))
                }
                OrbDirection::Bearish => {
                    format!("Close back above OR low {:.2}", orb.or_low.unwrap_or(px))
                }
            };
            out.push(result(
                match dir {
                    OrbDirection::Bullish => "opening_range_breakout",
                    OrbDirection::Bearish => "opening_range_breakdown",
                },
                direction,
                ts,
                px,
                data_quality,
                orb.evidence.clone(),
                orb.contradictions.clone(),
                inv,
                Some(0.65),
                Some(life),
                symbol,
            ));
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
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
    lifecycle: Option<&str>,
    symbol: &str,
) -> StrategyResult {
    StrategyResult {
        id: stable_id(strategy, direction, ts, symbol),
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
        lifecycle: lifecycle.map(|s| s.to_string()),
    }
}

pub fn to_signal_states(strategies: &[StrategyResult]) -> Vec<SignalState> {
    if strategies.is_empty() {
        return vec![SignalState {
            id: Uuid::nil().to_string(),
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
                    "{} {:?} [{}] — {}",
                    s.strategy,
                    s.direction,
                    s.lifecycle.as_deref().unwrap_or("n/a"),
                    s.evidence.first().cloned().unwrap_or_default()
                ),
                created_at: s.trigger_timestamp,
                data_quality: s.data_quality,
                live_recommendation: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use chrono_tz::America::New_York;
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

    /// NY regular-session bars with a confirmed 15m OR breakout on day 2.
    fn orb_fixture() -> Vec<Candle> {
        let mk = |y, m, d, hh, mm, o, h, l, c| {
            let local = New_York
                .with_ymd_and_hms(y, m, d, hh, mm, 0)
                .single()
                .unwrap();
            Candle {
                time: local.timestamp(),
                open: o,
                high: h,
                low: l,
                close: c,
                volume: Some(1000.0),
                incomplete: false,
            }
        };
        vec![
            mk(2026, 3, 9, 9, 30, 700.0, 710.0, 690.0, 705.0),
            mk(2026, 3, 9, 9, 35, 705.0, 712.0, 700.0, 708.0),
            mk(2026, 3, 9, 9, 40, 708.0, 715.0, 707.0, 714.0),
            mk(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
            mk(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
            mk(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2),
            mk(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5),
        ]
    }

    #[test]
    fn detects_bullish_regime() {
        let c = uptrend();
        let ind = compute_snapshot(&c);
        assert_eq!(classify_regime(&ind, &c), Regime::BullishTrend);
    }

    #[test]
    fn strategies_include_session_orb() {
        let c = orb_fixture();
        let ind = compute_snapshot(&c);
        let s = evaluate_strategies(&c, &ind, DataState::Delayed);
        assert!(
            s.iter().any(|x| x.strategy.contains("opening_range")),
            "got {:?}",
            s.iter().map(|x| &x.strategy).collect::<Vec<_>>()
        );
    }

    #[test]
    fn stable_ids_repeat() {
        let c = orb_fixture();
        let ind = compute_snapshot(&c);
        let a = evaluate_strategies(&c, &ind, DataState::Delayed);
        let b = evaluate_strategies(&c, &ind, DataState::Delayed);
        assert!(!a.is_empty());
        assert_eq!(a[0].id, b[0].id);
    }
}
