//! Session-aware opening range breakout / breakdown.
//! Inspired by day-trader-skill trader-scanner ORB (MIT) — reimplemented in Rust for SPY.

use chrono::{DateTime, TimeZone, Timelike, Utc};
use chrono_tz::America::New_York;
use optiondesk_core::{current_regular_session_candles, Candle};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrbDirection {
    Bullish,
    Bearish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrbLifecycle {
    Waiting,
    IncompleteRange,
    Triggered,
    AlreadyTriggered,
    Expired,
    Invalidated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningRangeConfig {
    /// Opening range length in minutes (5, 15, or 30).
    pub or_minutes: u32,
    /// Strategy evaluation bar size in minutes (e.g. 5).
    pub bar_minutes: u32,
    /// Optional minimum relative volume vs OR average (None = disabled).
    pub min_rvol: Option<f64>,
}

impl Default for OpeningRangeConfig {
    fn default() -> Self {
        Self {
            or_minutes: 15,
            bar_minutes: 5,
            min_rvol: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningRangeResult {
    pub lifecycle: OrbLifecycle,
    pub direction: Option<OrbDirection>,
    pub or_high: Option<f64>,
    pub or_low: Option<f64>,
    pub range_end_ny: Option<String>,
    pub trigger_timestamp: Option<DateTime<Utc>>,
    pub trigger_close: Option<f64>,
    pub evidence: Vec<String>,
    pub contradictions: Vec<String>,
    pub reason: String,
}

pub fn evaluate_opening_range(candles: &[Candle], cfg: &OpeningRangeConfig) -> OpeningRangeResult {
    if cfg.or_minutes < cfg.bar_minutes
        || !cfg.or_minutes.is_multiple_of(cfg.bar_minutes)
        || ![5, 15, 30].contains(&cfg.or_minutes)
    {
        return OpeningRangeResult {
            lifecycle: OrbLifecycle::IncompleteRange,
            direction: None,
            or_high: None,
            or_low: None,
            range_end_ny: None,
            trigger_timestamp: None,
            trigger_close: None,
            evidence: vec![],
            contradictions: vec![],
            reason: format!(
                "unsupported OR config or_minutes={} bar_minutes={}",
                cfg.or_minutes, cfg.bar_minutes
            ),
        };
    }

    let session: Vec<&Candle> = current_regular_session_candles(candles)
        .into_iter()
        .filter(|c| !c.incomplete)
        .collect();

    if session.is_empty() {
        return OpeningRangeResult {
            lifecycle: OrbLifecycle::IncompleteRange,
            direction: None,
            or_high: None,
            or_low: None,
            range_end_ny: None,
            trigger_timestamp: None,
            trigger_close: None,
            evidence: vec![],
            contradictions: vec![],
            reason: "no completed regular-session candles for current session".into(),
        };
    }

    let n_or = (cfg.or_minutes / cfg.bar_minutes) as usize;
    let expected_opens = expected_or_open_times(session[0].time, cfg.bar_minutes, n_or);
    let Some(expected_opens) = expected_opens else {
        return OpeningRangeResult {
            lifecycle: OrbLifecycle::IncompleteRange,
            direction: None,
            or_high: None,
            or_low: None,
            range_end_ny: None,
            trigger_timestamp: None,
            trigger_close: None,
            evidence: vec![],
            contradictions: vec![],
            reason: "cannot build expected OR grid for session".into(),
        };
    };

    let mut or_bars: Vec<&Candle> = Vec::with_capacity(n_or);
    for exp in &expected_opens {
        match session.iter().find(|c| c.time == *exp) {
            Some(c) if !c.incomplete => or_bars.push(*c),
            Some(_) => {
                return OpeningRangeResult {
                    lifecycle: OrbLifecycle::IncompleteRange,
                    direction: None,
                    or_high: None,
                    or_low: None,
                    range_end_ny: None,
                    trigger_timestamp: None,
                    trigger_close: None,
                    evidence: vec![],
                    contradictions: vec![],
                    reason: format!("OR candle at {exp} is incomplete"),
                };
            }
            None => {
                return OpeningRangeResult {
                    lifecycle: OrbLifecycle::IncompleteRange,
                    direction: None,
                    or_high: None,
                    or_low: None,
                    range_end_ny: None,
                    trigger_timestamp: None,
                    trigger_close: None,
                    evidence: vec![],
                    contradictions: vec![],
                    reason: format!("missing required OR candle open_ts={exp}"),
                };
            }
        }
    }

    let or_high = or_bars
        .iter()
        .map(|c| c.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let or_low = or_bars.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
    let range_end = expected_opens.last().copied().unwrap() + (cfg.bar_minutes as i64) * 60;
    let range_end_ny = DateTime::from_timestamp(range_end, 0).map(|t| {
        t.with_timezone(&New_York)
            .format("%Y-%m-%d %H:%M:%S %Z")
            .to_string()
    });

    // Bars after OR completes (open time >= range_end)
    let after: Vec<&Candle> = session
        .iter()
        .copied()
        .filter(|c| c.time >= range_end && !c.incomplete)
        .collect();

    if after.is_empty() {
        return OpeningRangeResult {
            lifecycle: OrbLifecycle::Waiting,
            direction: None,
            or_high: Some(or_high),
            or_low: Some(or_low),
            range_end_ny,
            trigger_timestamp: None,
            trigger_close: None,
            evidence: vec![format!("OR complete high={or_high:.2} low={or_low:.2}")],
            contradictions: vec![],
            reason: "waiting for first completed close outside opening range".into(),
        };
    }

    let avg_or_vol = {
        let vols: Vec<f64> = or_bars.iter().filter_map(|c| c.volume).collect();
        if vols.is_empty() {
            None
        } else {
            Some(vols.iter().sum::<f64>() / vols.len() as f64)
        }
    };

    let mut first: Option<(&Candle, OrbDirection)> = None;
    for c in &after {
        let bull = c.close > or_high; // strict
        let bear = c.close < or_low;
        if !bull && !bear {
            // Wick-only / equality does not qualify
            continue;
        }
        if let (Some(min_rvol), Some(avg), Some(v)) = (cfg.min_rvol, avg_or_vol, c.volume) {
            if avg > 0.0 && (v / avg) < min_rvol {
                continue;
            }
        }
        let dir = if bull {
            OrbDirection::Bullish
        } else {
            OrbDirection::Bearish
        };
        first = Some((*c, dir));
        break;
    }

    let Some((trigger, direction)) = first else {
        return OpeningRangeResult {
            lifecycle: OrbLifecycle::Waiting,
            direction: None,
            or_high: Some(or_high),
            or_low: Some(or_low),
            range_end_ny,
            trigger_timestamp: None,
            trigger_close: None,
            evidence: vec![format!("OR high={or_high:.2} low={or_low:.2}")],
            contradictions: vec!["no strict close outside range yet (wicks ignored)".into()],
            reason: "no confirmed breakout/breakdown close".into(),
        };
    };

    let trigger_ts = DateTime::from_timestamp(trigger.time + (cfg.bar_minutes as i64) * 60, 0);
    // Signal timestamp = triggering candle close
    let close_ts = trigger_ts.unwrap_or_else(Utc::now);

    // Already triggered: if last bar is beyond the first trigger, lifecycle is AlreadyTriggered
    let lifecycle = if after.last().map(|c| c.time) != Some(trigger.time) {
        OrbLifecycle::AlreadyTriggered
    } else {
        OrbLifecycle::Triggered
    };

    let evidence = vec![
        format!(
            "{:?} OR {}m: high={or_high:.2} low={or_low:.2}",
            direction, cfg.or_minutes
        ),
        format!(
            "Trigger close {:.2} at candle open_ts={} (strict beyond range)",
            trigger.close, trigger.time
        ),
    ];

    OpeningRangeResult {
        lifecycle,
        direction: Some(direction),
        or_high: Some(or_high),
        or_low: Some(or_low),
        range_end_ny,
        trigger_timestamp: Some(close_ts),
        trigger_close: Some(trigger.close),
        evidence,
        contradictions: vec!["Underlying directional research only — not an options order".into()],
        reason: "confirmed by completed close beyond opening range".into(),
    }
}

fn expected_or_open_times(any_session_ts: i64, bar_minutes: u32, n: usize) -> Option<Vec<i64>> {
    let dt = DateTime::from_timestamp(any_session_ts, 0)?;
    let ny = dt.with_timezone(&New_York);
    let day = ny.date_naive();
    let open_local = day.and_hms_opt(9, 30, 0)?;
    let open_ny = New_York.from_local_datetime(&open_local).single()?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = open_ny + chrono::Duration::minutes((bar_minutes as i64) * i as i64);
        // Grid sanity: minute aligned
        if !t.minute().is_multiple_of(bar_minutes) {
            return None;
        }
        out.push(t.timestamp());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use chrono_tz::America::New_York;

    #[allow(clippy::too_many_arguments)]
    fn c5(y: i32, m: u32, d: u32, hh: u32, mm: u32, o: f64, h: f64, l: f64, cl: f64) -> Candle {
        let local = New_York
            .with_ymd_and_hms(y, m, d, hh, mm, 0)
            .single()
            .unwrap();
        Candle {
            time: local.timestamp(),
            open: o,
            high: h,
            low: l,
            close: cl,
            volume: Some(1000.0),
            incomplete: false,
        }
    }

    fn session_day1_with_prior() -> Vec<Candle> {
        // Prior day noise — must NOT be used for OR
        let mut v = vec![
            c5(2026, 3, 9, 9, 30, 700.0, 710.0, 690.0, 705.0),
            c5(2026, 3, 9, 9, 35, 705.0, 712.0, 700.0, 708.0),
            c5(2026, 3, 9, 9, 40, 708.0, 715.0, 707.0, 714.0),
            c5(2026, 3, 9, 10, 0, 714.0, 720.0, 710.0, 718.0),
        ];
        // Current day OR 9:30-9:45 (three 5m bars), then breakout
        v.extend([
            c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.5, 100.5),
            c5(2026, 3, 10, 9, 35, 100.5, 101.5, 100.0, 101.0),
            c5(2026, 3, 10, 9, 40, 101.0, 102.0, 100.8, 101.2), // OR high=102 low=99.5
            c5(2026, 3, 10, 9, 45, 101.2, 103.0, 101.0, 102.5), // close > 102 → bullish
        ]);
        v
    }

    #[test]
    fn uses_current_session_not_dataset_head() {
        let candles = session_day1_with_prior();
        let r = evaluate_opening_range(&candles, &OpeningRangeConfig::default());
        assert!(matches!(
            r.lifecycle,
            OrbLifecycle::Triggered | OrbLifecycle::AlreadyTriggered
        ));
        assert_eq!(r.direction, Some(OrbDirection::Bullish));
        assert!((r.or_high.unwrap() - 102.0).abs() < 1e-9);
        assert!((r.or_low.unwrap() - 99.5).abs() < 1e-9);
        // Must not use prior-day 715 high
        assert!(r.or_high.unwrap() < 200.0);
    }

    #[test]
    fn rejects_missing_or_candle() {
        let mut candles = session_day1_with_prior();
        // Drop 9:35 of current day
        candles.retain(|c| {
            let ny = DateTime::from_timestamp(c.time, 0)
                .unwrap()
                .with_timezone(&New_York);
            !(ny.date_naive().day() == 10 && ny.hour() == 9 && ny.minute() == 35)
        });
        let r = evaluate_opening_range(&candles, &OpeningRangeConfig::default());
        assert_eq!(r.lifecycle, OrbLifecycle::IncompleteRange);
        assert!(r.reason.contains("missing"));
    }

    #[test]
    fn wick_only_break_rejected() {
        let mut candles = vec![
            c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 35, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 40, 100.0, 101.0, 99.0, 100.0), // OR high=101 low=99
            // Wick above 101 but close back inside
            c5(2026, 3, 10, 9, 45, 100.5, 102.0, 100.0, 100.8),
        ];
        let r = evaluate_opening_range(&candles, &OpeningRangeConfig::default());
        assert_eq!(r.lifecycle, OrbLifecycle::Waiting);
        assert!(r.direction.is_none());
        let _ = &mut candles;
    }

    #[test]
    fn bearish_breakdown_close() {
        let candles = vec![
            c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 35, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 40, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 45, 99.5, 100.0, 98.0, 98.5), // close < 99
        ];
        let r = evaluate_opening_range(&candles, &OpeningRangeConfig::default());
        assert_eq!(r.direction, Some(OrbDirection::Bearish));
        assert_eq!(r.lifecycle, OrbLifecycle::Triggered);
    }

    #[test]
    fn equality_does_not_trigger() {
        let candles = vec![
            c5(2026, 3, 10, 9, 30, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 35, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 40, 100.0, 101.0, 99.0, 100.0),
            c5(2026, 3, 10, 9, 45, 100.5, 101.0, 100.0, 101.0), // close == high
        ];
        let r = evaluate_opening_range(&candles, &OpeningRangeConfig::default());
        assert!(r.direction.is_none());
        assert_eq!(r.lifecycle, OrbLifecycle::Waiting);
    }
}
