//! Opening-range high/low for the current NYSE regular session (chart overlays).
//!
//! Uses the first `or_minutes` of regular session (default 15) from completed
//! candle highs/lows — time-window based, not the strict 5m OR grid used by
//! `skill-engine` / server ORB evaluation.

use chrono::{DateTime, TimeZone};
use chrono_tz::America::New_York;
use optiondesk_core::{current_regular_session_candles, Candle};

/// High/low over the first `or_minutes` of the current regular session (completed bars only).
pub fn session_or_high_low(candles: &[Candle], or_minutes: u32) -> (Option<f64>, Option<f64>) {
    if or_minutes == 0 {
        return (None, None);
    }

    let session: Vec<&Candle> = current_regular_session_candles(candles)
        .into_iter()
        .filter(|c| !c.incomplete)
        .collect();

    if session.is_empty() {
        return (None, None);
    }

    let Some(dt) = DateTime::from_timestamp(session[0].time, 0) else {
        return (None, None);
    };
    let ny = dt.with_timezone(&New_York);
    let day = ny.date_naive();
    let Some(open_local) = day.and_hms_opt(9, 30, 0) else {
        return (None, None);
    };
    let Some(open_ny) = New_York.from_local_datetime(&open_local).single() else {
        return (None, None);
    };
    let or_end_ts = (open_ny + chrono::Duration::minutes(or_minutes as i64)).timestamp();

    let mut high = f64::NEG_INFINITY;
    let mut low = f64::INFINITY;
    let mut any = false;
    for c in session {
        if c.time >= or_end_ts {
            break;
        }
        high = high.max(c.high);
        low = low.min(c.low);
        any = true;
    }

    if any {
        (Some(high), Some(low))
    } else {
        (None, None)
    }
}
