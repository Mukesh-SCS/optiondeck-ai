//! Versioned US equity session calendar (NYSE regular hours).
//! Version: 2026.1

use chrono::{Datelike, Duration, NaiveDate, Weekday};

pub const CALENDAR_VERSION: &str = "2026.1";

/// True if `d` is a full US equity market holiday (no regular session).
pub fn is_equity_holiday(d: NaiveDate) -> bool {
    let md = (d.month(), d.day());
    // Fixed-date holidays (observed adjustments are handled separately below).
    if matches!(md, (1, 1) | (6, 19) | (7, 4) | (12, 25)) {
        return true;
    }
    // Observed: if holiday falls on Sat → Fri prior; Sun → Mon after (common NYSE rule).
    if observed_fixed(d.year(), 1, 1) == d
        || observed_fixed(d.year(), 6, 19) == d
        || observed_fixed(d.year(), 7, 4) == d
        || observed_fixed(d.year(), 12, 25) == d
    {
        return true;
    }
    d == thanksgiving(d.year())
        || d == memorial_day(d.year())
        || d == labor_day(d.year())
        || d == mlk_day(d.year())
        || d == presidents_day(d.year())
        || d == good_friday(d.year())
}

/// Early close at 13:00 ET (day after Thanksgiving; Christmas Eve when weekday).
pub fn is_early_close(d: NaiveDate) -> bool {
    if matches!(d.weekday(), Weekday::Sat | Weekday::Sun) || is_equity_holiday(d) {
        return false;
    }
    let thanks = thanksgiving(d.year());
    d == thanks + Duration::days(1) || (d.month() == 12 && d.day() == 24)
}

pub fn is_trading_day(d: NaiveDate) -> bool {
    !matches!(d.weekday(), Weekday::Sat | Weekday::Sun) && !is_equity_holiday(d)
}

fn observed_fixed(year: i32, month: u32, day: u32) -> NaiveDate {
    let d = NaiveDate::from_ymd_opt(year, month, day).unwrap();
    match d.weekday() {
        Weekday::Sat => d - Duration::days(1),
        Weekday::Sun => d + Duration::days(1),
        _ => d,
    }
}

fn nth_weekday(year: i32, month: u32, weekday: Weekday, n: u32) -> NaiveDate {
    let mut d = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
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

fn last_weekday(year: i32, month: u32, weekday: Weekday) -> NaiveDate {
    let mut d = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap() - Duration::days(1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap() - Duration::days(1)
    };
    while d.weekday() != weekday {
        d -= Duration::days(1);
    }
    d
}

pub fn thanksgiving(year: i32) -> NaiveDate {
    nth_weekday(year, 11, Weekday::Thu, 4)
}
pub fn memorial_day(year: i32) -> NaiveDate {
    last_weekday(year, 5, Weekday::Mon)
}
pub fn labor_day(year: i32) -> NaiveDate {
    nth_weekday(year, 9, Weekday::Mon, 1)
}
pub fn mlk_day(year: i32) -> NaiveDate {
    nth_weekday(year, 1, Weekday::Mon, 3)
}
pub fn presidents_day(year: i32) -> NaiveDate {
    nth_weekday(year, 2, Weekday::Mon, 3)
}

/// Meeus/Jones/Butcher Easter → Good Friday.
pub fn good_friday(year: i32) -> NaiveDate {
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
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).unwrap() - Duration::days(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn thanksgiving_2026() {
        assert_eq!(
            thanksgiving(2026),
            NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()
        );
    }

    #[test]
    fn july4_weekend_observed() {
        // 2026-07-04 is Saturday → observed Friday 2026-07-03
        let fri = NaiveDate::from_ymd_opt(2026, 7, 3).unwrap();
        assert!(is_equity_holiday(fri));
        assert!(!is_trading_day(fri));
    }

    #[test]
    fn early_close_day_after_thanksgiving() {
        let d = thanksgiving(2026) + Duration::days(1);
        assert!(is_early_close(d));
        assert!(is_trading_day(d));
    }
}
