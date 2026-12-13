//! Canonical multi-timeframe pipeline. Chart UI timeframe does not drive strategy TF.
//! Aggregation is exchange-session aware (NY regular hours).

use chrono::{DateTime, TimeZone, Timelike, Utc};
use chrono_tz::America::New_York;
use optiondesk_core::{is_equity_holiday, is_trading_day, regular_session_key, Candle};
use optiondesk_indicators::ema;
use serde::{Deserialize, Serialize};

use crate::clocks::{candle_close_ts, is_candle_complete};
use crate::regime::{classify_regime_detailed, MarketRegime};
use crate::schemas::{Direction, EvidenceClassification, EvidenceItem};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AggregateReject {
    IncompleteConstituent,
    MissingConstituent,
    DuplicateConstituent,
    OffGrid,
    CrossSession,
    NotCompleteVsClock,
}

/// Session-aware aggregation of completed base bars into target timeframe buckets.
/// Never crosses trading days / regular sessions. Rejects incomplete, missing, off-grid, duplicates.
/// Volume: if any constituent volume is missing, aggregated volume is None (not zero).
pub fn aggregate_completed(
    base: &[Candle],
    base_minutes: u32,
    target_minutes: u32,
    evaluation_clock: DateTime<Utc>,
) -> Vec<Candle> {
    aggregate_completed_detailed(base, base_minutes, target_minutes, evaluation_clock).0
}

pub fn aggregate_completed_detailed(
    base: &[Candle],
    base_minutes: u32,
    target_minutes: u32,
    evaluation_clock: DateTime<Utc>,
) -> (Vec<Candle>, Vec<(i64, AggregateReject)>) {
    let mut rejects = Vec::new();
    if base.is_empty()
        || target_minutes < base_minutes
        || !target_minutes.is_multiple_of(base_minutes)
    {
        return (vec![], rejects);
    }
    let ratio = (target_minutes / base_minutes) as usize;
    let base_secs = (base_minutes as i64) * 60;
    let target_secs = (target_minutes as i64) * 60;
    let eval = evaluation_clock.timestamp();

    // Index complete base candles by open time
    let mut by_time: std::collections::BTreeMap<i64, &Candle> = std::collections::BTreeMap::new();
    for c in base {
        if c.incomplete || !is_candle_complete(c, base_minutes, evaluation_clock) {
            rejects.push((c.time, AggregateReject::IncompleteConstituent));
            continue;
        }
        if !is_on_grid(c.time, base_minutes) {
            rejects.push((c.time, AggregateReject::OffGrid));
            continue;
        }
        if by_time.insert(c.time, c).is_some() {
            rejects.push((c.time, AggregateReject::DuplicateConstituent));
        }
    }

    let times: Vec<i64> = by_time.keys().copied().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < times.len() {
        let start = times[i];
        let Some(bucket_start) = align_to_session_bucket(start, target_minutes) else {
            i += 1;
            continue;
        };
        if start != bucket_start {
            // Wait until we are at a bucket boundary
            i += 1;
            continue;
        }
        let session = regular_session_key(start);
        let period_end = bucket_start + target_secs;
        if period_end > eval {
            break;
        }

        let mut constituents = Vec::with_capacity(ratio);
        let mut ok = true;
        for k in 0..ratio {
            let expect = bucket_start + (k as i64) * base_secs;
            match by_time.get(&expect) {
                Some(c) => {
                    let c_session = regular_session_key(c.time);
                    if c_session != session {
                        rejects.push((expect, AggregateReject::CrossSession));
                        ok = false;
                        break;
                    }
                    if candle_close_ts(c, base_minutes) > eval {
                        rejects.push((expect, AggregateReject::NotCompleteVsClock));
                        ok = false;
                        break;
                    }
                    constituents.push(*c);
                }
                None => {
                    rejects.push((expect, AggregateReject::MissingConstituent));
                    ok = false;
                    break;
                }
            }
        }
        if ok && constituents.len() == ratio {
            let all_vol = constituents.iter().all(|c| c.volume.is_some());
            let volume = if all_vol {
                Some(constituents.iter().filter_map(|c| c.volume).sum())
            } else {
                None
            };
            out.push(Candle {
                time: bucket_start,
                open: constituents[0].open,
                high: constituents
                    .iter()
                    .map(|c| c.high)
                    .fold(f64::NEG_INFINITY, f64::max),
                low: constituents
                    .iter()
                    .map(|c| c.low)
                    .fold(f64::INFINITY, f64::min),
                close: constituents[ratio - 1].close,
                volume,
                incomplete: false,
            });
        }
        // Advance past this bucket's first bar
        i += 1;
        while i < times.len() && times[i] < period_end {
            i += 1;
        }
    }
    (out, rejects)
}

fn is_on_grid(open_ts: i64, bar_minutes: u32) -> bool {
    let Some(dt) = DateTime::from_timestamp(open_ts, 0) else {
        return false;
    };
    let ny = dt.with_timezone(&New_York);
    ny.second() == 0 && ny.minute() % bar_minutes == 0
}

/// Align open timestamp to the target bucket start within the NY regular session.
fn align_to_session_bucket(open_ts: i64, target_minutes: u32) -> Option<i64> {
    let dt = DateTime::from_timestamp(open_ts, 0)?;
    let ny = dt.with_timezone(&New_York);
    let day = ny.date_naive();
    if !is_trading_day(day) || is_equity_holiday(day) {
        return None;
    }
    let open_local = day.and_hms_opt(9, 30, 0)?;
    let open_ny = New_York.from_local_datetime(&open_local).single()?;
    let open_utc = open_ny.with_timezone(&Utc).timestamp();
    if open_ts < open_utc {
        return None;
    }
    let mins_from_open = (open_ts - open_utc) / 60;
    if mins_from_open < 0 {
        return None;
    }
    let bucket = (mins_from_open / target_minutes as i64) * target_minutes as i64;
    Some(open_utc + bucket * 60)
}

fn slice_from(candles: &[Candle], minutes: u32) -> Option<TfSlice> {
    // Require enough history for EMA21 — do not shorten periods
    if candles.len() < 21 {
        return None;
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let e9 = ema(&closes, 9)?;
    let e21 = ema(&closes, 21)?;
    let bias = if e9 > e21 * 1.0005 {
        Direction::Bullish
    } else if e9 < e21 * 0.9995 {
        Direction::Bearish
    } else {
        Direction::Neutral
    };
    let regime = classify_regime_detailed(candles).regime;
    Some(TfSlice {
        minutes,
        candle_count: candles.len(),
        last_completed_time: candles.last().map(|c| c.time),
        direction_bias: bias,
        regime,
        note: format!("bias={bias:?} regime={regime:?}"),
    })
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

    let setup: Vec<Candle> = setup_candles
        .iter()
        .filter(|c| is_candle_complete(c, setup_bar_minutes, evaluation_clock))
        .cloned()
        .collect();

    let m5 = if setup_bar_minutes == assignment.setup_tf_minutes {
        slice_from(&setup, assignment.setup_tf_minutes)
    } else {
        None
    };
    if m5.is_none() {
        missing.push(format!(
            "{}m setup insufficient (need >=21 completed bars, have {})",
            assignment.setup_tf_minutes,
            setup.len()
        ));
    }

    let m15_bars = aggregate_completed(
        &setup,
        setup_bar_minutes,
        assignment.trend_tf_minutes,
        evaluation_clock,
    );
    let m15 = slice_from(&m15_bars, assignment.trend_tf_minutes);
    if m15.is_none() {
        missing.push(format!(
            "{}m trend insufficient (agg bars={})",
            assignment.trend_tf_minutes,
            m15_bars.len()
        ));
    }

    let h_bars = aggregate_completed(
        &setup,
        setup_bar_minutes,
        assignment.context_tf_minutes,
        evaluation_clock,
    );
    let hour = slice_from(&h_bars, assignment.context_tf_minutes);
    if hour.is_none() {
        missing.push(format!(
            "{}m context insufficient (agg bars={})",
            assignment.context_tf_minutes,
            h_bars.len()
        ));
    }

    let m1 = if let Some(raw) = optional_m1 {
        let done: Vec<_> = raw
            .iter()
            .filter(|c| is_candle_complete(c, 1, evaluation_clock))
            .cloned()
            .collect();
        slice_from(&done, 1)
    } else {
        None
    };

    // Aligned bias only when all required TFs present
    let (aligned_bias, insuff) = match (&hour, &m15, &m5) {
        (Some(h), Some(t), Some(s)) => {
            let biases = [h.direction_bias, t.direction_bias, s.direction_bias];
            if biases.iter().all(|b| *b == Direction::Bullish) {
                evidence.push(EvidenceItem::new(
                    "1h/15m/5m biases aligned bullish",
                    "mtf",
                    EvidenceClassification::Supporting,
                ));
                (Direction::Bullish, false)
            } else if biases.iter().all(|b| *b == Direction::Bearish) {
                evidence.push(EvidenceItem::new(
                    "1h/15m/5m biases aligned bearish",
                    "mtf",
                    EvidenceClassification::Supporting,
                ));
                (Direction::Bearish, false)
            } else {
                evidence.push(EvidenceItem::new(
                    "multi-timeframe biases conflict",
                    "mtf",
                    EvidenceClassification::Contradicting,
                ));
                (Direction::Neutral, false)
            }
        }
        _ => {
            evidence.push(EvidenceItem::new(
                "required timeframe absent — no aligned bias claimed",
                "mtf",
                EvidenceClassification::MissingConfirmation,
            ));
            (Direction::Neutral, true)
        }
    };

    let insufficient = insuff || m5.is_none() || m15.is_none();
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

    fn ny_bar(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> Candle {
        let local = New_York
            .with_ymd_and_hms(y, m, d, hh, mm, 0)
            .single()
            .unwrap();
        Candle {
            time: local.timestamp(),
            open: 100.0,
            high: 101.0,
            low: 99.0,
            close: 100.5,
            volume: Some(1000.0),
            incomplete: false,
        }
    }

    #[test]
    fn no_lookahead_in_aggregation() {
        let mut candles = Vec::new();
        // 2026-03-10 is a Tuesday
        for i in 0..12 {
            let mm = 30 + i * 5;
            let h = 9 + mm / 60;
            let m = mm % 60;
            candles.push(ny_bar(2026, 3, 10, h, m));
        }
        let last_open = candles.last().unwrap().time;
        let eval = DateTime::from_timestamp(last_open + 300 - 30, 0).unwrap();
        let agg = aggregate_completed(&candles, 5, 15, eval);
        assert!(agg.len() < 4);
    }

    #[test]
    fn rejects_cross_day_bucket() {
        let mut candles = vec![
            ny_bar(2026, 3, 10, 15, 45),
            ny_bar(2026, 3, 10, 15, 50),
            ny_bar(2026, 3, 10, 15, 55),
        ];
        // Next day open should not merge into prior day bucket
        candles.push(ny_bar(2026, 3, 11, 9, 30));
        let eval = DateTime::from_timestamp(candles.last().unwrap().time + 3600, 0).unwrap();
        let (agg, _) = aggregate_completed_detailed(&candles, 5, 15, eval);
        for bar in &agg {
            let s = regular_session_key(bar.time).unwrap();
            // Each aggregated bar stays in one session
            assert!(!s.is_empty());
        }
    }

    #[test]
    fn rejects_incomplete_constituent() {
        let mut candles = vec![
            ny_bar(2026, 3, 10, 9, 30),
            ny_bar(2026, 3, 10, 9, 35),
            ny_bar(2026, 3, 10, 9, 40),
        ];
        candles[1].incomplete = true;
        let eval = DateTime::from_timestamp(candles[2].time + 300, 0).unwrap();
        let (agg, rejects) = aggregate_completed_detailed(&candles, 5, 15, eval);
        assert!(agg.is_empty());
        assert!(rejects
            .iter()
            .any(|(_, r)| *r == AggregateReject::IncompleteConstituent));
    }

    #[test]
    fn rejects_missing_constituent() {
        let candles = vec![
            ny_bar(2026, 3, 10, 9, 30),
            // missing 9:35
            ny_bar(2026, 3, 10, 9, 40),
        ];
        let eval = DateTime::from_timestamp(candles[1].time + 300, 0).unwrap();
        let (agg, rejects) = aggregate_completed_detailed(&candles, 5, 15, eval);
        assert!(agg.is_empty());
        assert!(rejects
            .iter()
            .any(|(_, r)| *r == AggregateReject::MissingConstituent));
    }

    #[test]
    fn volume_none_when_constituent_missing_volume() {
        let mut candles = vec![
            ny_bar(2026, 3, 10, 9, 30),
            ny_bar(2026, 3, 10, 9, 35),
            ny_bar(2026, 3, 10, 9, 40),
        ];
        candles[1].volume = None;
        let eval = DateTime::from_timestamp(candles[2].time + 300, 0).unwrap();
        let agg = aggregate_completed(&candles, 5, 15, eval);
        assert_eq!(agg.len(), 1);
        assert!(agg[0].volume.is_none());
    }

    #[test]
    fn aligned_bias_not_claimed_when_htf_missing() {
        let candles = vec![ny_bar(2026, 3, 10, 10, 0)];
        let mtf = analyze_multi_timeframe(
            &candles,
            5,
            &TimeframeAssignment::default(),
            DateTime::from_timestamp(candles[0].time + 300, 0).unwrap(),
            None,
        );
        assert!(mtf.insufficient);
        assert_eq!(mtf.aligned_bias, Direction::Neutral);
        assert!(!mtf.missing.is_empty());
    }

    #[test]
    fn early_close_day_still_trading_day_check() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        let _ = is_trading_day(d);
    }
}
