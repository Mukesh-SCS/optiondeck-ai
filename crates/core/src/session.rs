use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use chrono_tz::America::New_York;

use crate::calendar::{self, is_early_close, is_equity_holiday, is_trading_day};
use crate::{Candle, MarketSession, MarketStatus};

/// NYSE regular session helpers using America/New_York (handles DST).
#[derive(Debug, Clone, Default)]
pub struct NySessionClock;

impl NySessionClock {
    pub fn now_ny() -> DateTime<chrono_tz::Tz> {
        Utc::now().with_timezone(&New_York)
    }

    pub fn classify(now_utc: DateTime<Utc>) -> MarketSession {
        let ny = now_utc.with_timezone(&New_York);
        if matches!(ny.weekday(), Weekday::Sat | Weekday::Sun) {
            return MarketSession::Weekend;
        }
        if is_equity_holiday(ny.date_naive()) {
            return MarketSession::Holiday;
        }

        let t = ny.time();
        let pre_open = NaiveTime::from_hms_opt(4, 0, 0).unwrap();
        let open = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
        let close = if is_early_close(ny.date_naive()) {
            NaiveTime::from_hms_opt(13, 0, 0).unwrap()
        } else {
            NaiveTime::from_hms_opt(16, 0, 0).unwrap()
        };
        let after_end = NaiveTime::from_hms_opt(20, 0, 0).unwrap();

        if is_early_close(ny.date_naive()) && t >= open && t < close {
            return MarketSession::EarlyClose;
        }
        if t >= open && t < close {
            MarketSession::Regular
        } else if t >= pre_open && t < open {
            MarketSession::PreMarket
        } else if t >= close && t < after_end {
            MarketSession::AfterHours
        } else {
            MarketSession::Closed
        }
    }

    pub fn status(symbol: impl Into<String>, now_utc: DateTime<Utc>) -> MarketStatus {
        let session = Self::classify(now_utc);
        let ny = now_utc.with_timezone(&New_York);
        let is_open = matches!(
            session,
            MarketSession::Regular
                | MarketSession::EarlyClose
                | MarketSession::PreMarket
                | MarketSession::AfterHours
        );
        let mut notes = vec![format!("calendar {}", calendar::CALENDAR_VERSION)];
        match session {
            MarketSession::Weekend => notes.push("Weekend — equities closed".into()),
            MarketSession::Holiday => notes.push("US equity holiday — market closed".into()),
            MarketSession::EarlyClose => notes.push("Early close session (1:00 PM ET)".into()),
            MarketSession::Closed => {
                notes.push("Outside extended hours — showing last available data".into())
            }
            MarketSession::PreMarket => notes.push("Pre-market session".into()),
            MarketSession::AfterHours => notes.push("After-hours session".into()),
            MarketSession::Regular => notes.push("Regular trading session".into()),
            MarketSession::Unknown => notes.push("Session unknown".into()),
        }

        MarketStatus {
            symbol: symbol.into(),
            session,
            is_open,
            timezone: "America/New_York".into(),
            as_of: now_utc,
            as_of_ny: ny.format("%Y-%m-%d %H:%M:%S %Z").to_string(),
            next_regular_open_ny: next_regular_open(now_utc).map(|d| {
                d.with_timezone(&New_York)
                    .format("%Y-%m-%d %H:%M:%S %Z")
                    .to_string()
            }),
            notes,
        }
    }
}

/// NY calendar date for a candle open time.
pub fn ny_date(ts_utc: i64) -> Option<NaiveDate> {
    DateTime::from_timestamp(ts_utc, 0).map(|t| t.with_timezone(&New_York).date_naive())
}

/// True if candle open is inside regular session [9:30, close) ET.
pub fn is_regular_session_bar(ts_utc: i64) -> bool {
    let Some(dt) = DateTime::from_timestamp(ts_utc, 0) else {
        return false;
    };
    let ny = dt.with_timezone(&New_York);
    if !is_trading_day(ny.date_naive()) {
        return false;
    }
    let t = ny.time();
    let open = NaiveTime::from_hms_opt(9, 30, 0).unwrap();
    let close = if is_early_close(ny.date_naive()) {
        NaiveTime::from_hms_opt(13, 0, 0).unwrap()
    } else {
        NaiveTime::from_hms_opt(16, 0, 0).unwrap()
    };
    t >= open && t < close
}

/// Session key for regular-hours grouping: YYYY-MM-DD in America/New_York.
pub fn regular_session_key(ts_utc: i64) -> Option<String> {
    if !is_regular_session_bar(ts_utc) {
        return None;
    }
    ny_date(ts_utc).map(|d| d.format("%Y-%m-%d").to_string())
}

/// Candles belonging to the latest regular session present in the series.
pub fn current_regular_session_candles(candles: &[Candle]) -> Vec<&Candle> {
    let Some(last_key) = candles
        .iter()
        .rev()
        .find_map(|c| regular_session_key(c.time))
    else {
        return vec![];
    };
    candles
        .iter()
        .filter(|c| regular_session_key(c.time).as_deref() == Some(last_key.as_str()))
        .collect()
}

/// Prior completed regular session (calendar day before the current session key).
pub fn previous_regular_session_hl(candles: &[Candle]) -> (Option<f64>, Option<f64>) {
    let keys: Vec<String> = {
        let mut v = Vec::new();
        for c in candles {
            if let Some(k) = regular_session_key(c.time) {
                if v.last().map(|x| x != &k).unwrap_or(true) {
                    v.push(k);
                }
            }
        }
        v
    };
    if keys.len() < 2 {
        return (None, None);
    }
    let prev = &keys[keys.len() - 2];
    let bars: Vec<_> = candles
        .iter()
        .filter(|c| regular_session_key(c.time).as_deref() == Some(prev.as_str()))
        .collect();
    let high = bars.iter().map(|c| c.high).reduce(f64::max);
    let low = bars.iter().map(|c| c.low).reduce(f64::min);
    (high, low)
}

/// Session open / high / low / last from current regular session only.
pub fn current_session_ohlc(
    candles: &[Candle],
) -> (Option<f64>, Option<f64>, Option<f64>, Option<f64>) {
    let sess = current_regular_session_candles(candles);
    if sess.is_empty() {
        return (None, None, None, None);
    }
    (
        sess.first().map(|c| c.open),
        sess.iter().map(|c| c.high).reduce(f64::max),
        sess.iter().map(|c| c.low).reduce(f64::min),
        sess.last().map(|c| c.close),
    )
}

/// Next regular open at 09:30 America/New_York on a trading day.
pub fn next_regular_open(now_utc: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let ny_now = now_utc.with_timezone(&New_York);
    let mut day = ny_now.date_naive();
    for _ in 0..14 {
        if is_trading_day(day) {
            let open_local = day.and_hms_opt(9, 30, 0)?;
            let open_ny = New_York.from_local_datetime(&open_local).single()?;
            if open_ny > ny_now {
                return Some(open_ny.with_timezone(&Utc));
            }
        }
        day += Duration::days(1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn weekend_closed() {
        let t = Utc.with_ymd_and_hms(2026, 3, 7, 15, 0, 0).unwrap();
        assert_eq!(NySessionClock::classify(t), MarketSession::Weekend);
    }

    #[test]
    fn regular_session() {
        // Monday 2026-03-09 15:00 UTC = 11:00 ET (EDT)
        let t = Utc.with_ymd_and_hms(2026, 3, 9, 15, 0, 0).unwrap();
        assert_eq!(NySessionClock::classify(t), MarketSession::Regular);
    }

    #[test]
    fn next_open_from_weekend() {
        let sat = Utc.with_ymd_and_hms(2026, 3, 7, 18, 0, 0).unwrap();
        let next = next_regular_open(sat).unwrap();
        let ny = next.with_timezone(&New_York);
        assert_eq!(
            ny.date_naive(),
            NaiveDate::from_ymd_opt(2026, 3, 9).unwrap()
        );
        assert_eq!(ny.time(), NaiveTime::from_hms_opt(9, 30, 0).unwrap());
    }

    #[test]
    fn next_open_same_day_before_bell() {
        // 2026-03-09 12:00 UTC = 08:00 EDT
        let t = Utc.with_ymd_and_hms(2026, 3, 9, 12, 0, 0).unwrap();
        let next = next_regular_open(t).unwrap();
        let ny = next.with_timezone(&New_York);
        assert_eq!(
            ny.date_naive(),
            NaiveDate::from_ymd_opt(2026, 3, 9).unwrap()
        );
    }

    #[test]
    fn next_open_after_close_is_next_day() {
        // 2026-03-09 21:00 UTC = 17:00 EDT
        let t = Utc.with_ymd_and_hms(2026, 3, 9, 21, 0, 0).unwrap();
        let next = next_regular_open(t).unwrap();
        let ny = next.with_timezone(&New_York);
        assert_eq!(
            ny.date_naive(),
            NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()
        );
    }

    #[test]
    fn dst_spring_forward_open() {
        // 2026-03-08 is DST start (second Sunday). Monday Mar 9 is EDT.
        let mon_open_utc =
            next_regular_open(Utc.with_ymd_and_hms(2026, 3, 8, 12, 0, 0).unwrap()).unwrap();
        // 9:30 EDT = 13:30 UTC
        assert_eq!(
            mon_open_utc,
            Utc.with_ymd_and_hms(2026, 3, 9, 13, 30, 0).unwrap()
        );
    }
}
