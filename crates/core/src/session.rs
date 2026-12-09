use chrono::{DateTime, Datelike, Duration, NaiveTime, TimeZone, Utc, Weekday};
use chrono_tz::America::New_York;

use crate::{MarketSession, MarketStatus};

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
        // Minimal holiday set (extend later). Dates are NY calendar dates.
        if is_us_equity_holiday(ny.date_naive()) {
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
            MarketSession::Regular | MarketSession::EarlyClose | MarketSession::PreMarket | MarketSession::AfterHours
        );
        let mut notes = vec![];
        match session {
            MarketSession::Weekend => notes.push("Weekend — equities closed".into()),
            MarketSession::Holiday => notes.push("US equity holiday — market closed".into()),
            MarketSession::EarlyClose => notes.push("Early close session (1:00 PM ET)".into()),
            MarketSession::Closed => notes.push("Outside extended hours — showing last available data".into()),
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

fn is_us_equity_holiday(d: chrono::NaiveDate) -> bool {
    // Fixed / observed approximations for common holidays (extend as needed).
    let md = (d.month(), d.day());
    matches!(
        md,
        (1, 1) | (6, 19) | (7, 4) | (12, 25)
    ) || thanksgiving(d.year()) == d
        || memorial_day(d.year()) == d
        || labor_day(d.year()) == d
        || mlk_day(d.year()) == d
        || presidents_day(d.year()) == d
        || good_friday_approx(d.year()) == d
}

fn is_early_close(d: chrono::NaiveDate) -> bool {
    // Day after Thanksgiving and Christmas Eve when weekday.
    let thanks = thanksgiving(d.year());
    d == thanks + Duration::days(1) || (d.month() == 12 && d.day() == 24 && !matches!(d.weekday(), Weekday::Sat | Weekday::Sun))
}

fn nth_weekday(year: i32, month: u32, weekday: Weekday, n: u32) -> chrono::NaiveDate {
    let mut d = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let mut count = 0u32;
    loop {
        if d.weekday() == weekday {
            count += 1;
            if count == n {
                return d;
            }
        }
        d += Duration::days(1);
    }
}

fn last_weekday(year: i32, month: u32, weekday: Weekday) -> chrono::NaiveDate {
    let mut d = if month == 12 {
        chrono::NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap() - Duration::days(1)
    } else {
        chrono::NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap() - Duration::days(1)
    };
    while d.weekday() != weekday {
        d -= Duration::days(1);
    }
    d
}

fn thanksgiving(year: i32) -> chrono::NaiveDate {
    nth_weekday(year, 11, Weekday::Thu, 4)
}
fn memorial_day(year: i32) -> chrono::NaiveDate {
    last_weekday(year, 5, Weekday::Mon)
}
fn labor_day(year: i32) -> chrono::NaiveDate {
    nth_weekday(year, 9, Weekday::Mon, 1)
}
fn mlk_day(year: i32) -> chrono::NaiveDate {
    nth_weekday(year, 1, Weekday::Mon, 3)
}
fn presidents_day(year: i32) -> chrono::NaiveDate {
    nth_weekday(year, 2, Weekday::Mon, 3)
}
/// Approximation: not a full ecclesiastical calendar — good enough for research tooling.
fn good_friday_approx(year: i32) -> chrono::NaiveDate {
    // Meeus/Jones/Butcher algorithm for Easter Sunday, then -2 days.
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = ((h + l - 7 * m + 114) % 31) + 1;
    chrono::NaiveDate::from_ymd_opt(year, month as u32, day as u32).unwrap() - Duration::days(2)
}

fn next_regular_open(now_utc: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let mut ny = now_utc.with_timezone(&New_York);
    for _ in 0..10 {
        let open = ny.date_naive().and_hms_opt(9, 30, 0)?;
        let open_ny = New_York.from_local_datetime(&open).single()?;
        if open_ny > ny
            && !matches!(open_ny.weekday(), Weekday::Sat | Weekday::Sun)
            && !is_us_equity_holiday(open_ny.date_naive())
        {
            return Some(open_ny.with_timezone(&Utc));
        }
        ny = (ny.date_naive() + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .map(|ndt| New_York.from_local_datetime(&ndt).single())?
            .unwrap()
            .with_timezone(&New_York);
        // Advance to next calendar day midnight NY
        let next = ny.date_naive() + Duration::days(1);
        ny = New_York
            .from_local_datetime(&next.and_hms_opt(0, 1, 0)?)
            .single()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekend_closed() {
        // Saturday 2026-03-07
        let t = Utc.with_ymd_and_hms(2026, 3, 7, 15, 0, 0).unwrap();
        assert_eq!(NySessionClock::classify(t), MarketSession::Weekend);
    }

    #[test]
    fn regular_session() {
        // Monday 2026-03-09 15:00 UTC = 11:00 ET (EDT, UTC-4)
        let t = Utc.with_ymd_and_hms(2026, 3, 9, 15, 0, 0).unwrap();
        assert_eq!(NySessionClock::classify(t), MarketSession::Regular);
    }
}
