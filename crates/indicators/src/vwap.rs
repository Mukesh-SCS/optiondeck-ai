//! Session-aware VWAP with America/New_York regular-session resets.

use optiondesk_core::{is_regular_session_bar, regular_session_key, Candle};

/// Point-in-time VWAP for the current (latest) regular session only.
pub fn session_vwap(candles: &[Candle]) -> Option<f64> {
    let series = session_vwap_series(candles);
    series.into_iter().rev().find_map(|v| v)
}

/// VWAP series aligned 1:1 with input candles.
///
/// - Regular-session bars accumulate VWAP from that session's 9:30 ET open.
/// - Cumulative PV/volume resets whenever the NY session key changes.
/// - Non-regular-session bars are `None` (no misleading bridge across sessions).
/// - Bars with missing/non-positive volume are skipped for accumulation; the
///   series value remains the last valid VWAP within the session when possible.
pub fn session_vwap_series(candles: &[Candle]) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(candles.len());
    let mut session: Option<String> = None;
    let mut pv = 0.0;
    let mut vol = 0.0;
    let mut last_vwap: Option<f64> = None;

    for c in candles {
        if !is_regular_session_bar(c.time) {
            out.push(None);
            continue;
        }
        let key = match regular_session_key(c.time) {
            Some(k) => k,
            None => {
                out.push(None);
                continue;
            }
        };
        if session.as_ref() != Some(&key) {
            session = Some(key);
            pv = 0.0;
            vol = 0.0;
            last_vwap = None;
        }

        let v = c.volume.unwrap_or(0.0);
        if v.is_finite() && v > 0.0 {
            let tp = (c.high + c.low + c.close) / 3.0;
            if tp.is_finite() {
                pv += tp * v;
                vol += v;
                last_vwap = Some(pv / vol);
            }
        }
        out.push(last_vwap);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    /// Build a regular-session 5m bar open at HH:MM ET on the given Y-M-D (assume EDT UTC-4).
    fn bar_et(
        y: i32,
        m: u32,
        d: u32,
        hh: u32,
        mm: u32,
        ohlc: (f64, f64, f64, f64),
        vol: f64,
    ) -> Candle {
        // Use FixedOffset via chrono_tz America/New_York
        use chrono_tz::America::New_York;
        let local = New_York
            .with_ymd_and_hms(y, m, d, hh, mm, 0)
            .single()
            .unwrap();
        let utc = local.with_timezone(&Utc);
        Candle {
            time: utc.timestamp(),
            open: ohlc.0,
            high: ohlc.1,
            low: ohlc.2,
            close: ohlc.3,
            volume: Some(vol),
            incomplete: false,
        }
    }

    #[test]
    fn two_sessions_reset_independently() {
        // Day A: price ~100, heavy volume → VWAP near 100
        let mut candles = vec![
            bar_et(2026, 3, 9, 9, 30, (100.0, 101.0, 99.0, 100.5), 1_000.0),
            bar_et(2026, 3, 9, 9, 35, (100.5, 101.0, 100.0, 100.8), 1_000.0),
            bar_et(2026, 3, 9, 9, 40, (100.8, 101.2, 100.5, 101.0), 1_000.0),
        ];
        // Day B: price ~500, light vs different — VWAP must not blend day A
        candles.extend([
            bar_et(2026, 3, 10, 9, 30, (500.0, 501.0, 499.0, 500.5), 100.0),
            bar_et(2026, 3, 10, 9, 35, (500.5, 502.0, 500.0, 501.0), 100.0),
            bar_et(2026, 3, 10, 9, 40, (501.0, 502.0, 500.5, 501.5), 100.0),
        ]);

        let series = session_vwap_series(&candles);
        assert_eq!(series.len(), 6);

        let day_a_last = series[2].unwrap();
        let day_b_last = series[5].unwrap();
        assert!(
            (day_a_last - 100.0).abs() < 5.0,
            "day A VWAP should be near 100, got {day_a_last}"
        );
        assert!(
            (day_b_last - 500.0).abs() < 5.0,
            "day B VWAP should be near 500, got {day_b_last}"
        );
        assert!(
            (day_b_last - day_a_last).abs() > 100.0,
            "sessions must not blend"
        );

        let latest = session_vwap(&candles).unwrap();
        assert!((latest - day_b_last).abs() < 1e-9);
    }

    #[test]
    fn extended_hours_are_none() {
        use chrono_tz::America::New_York;
        let pre = New_York
            .with_ymd_and_hms(2026, 3, 9, 8, 0, 0)
            .single()
            .unwrap();
        let c = Candle {
            time: pre.timestamp(),
            open: 100.0,
            high: 101.0,
            low: 99.0,
            close: 100.5,
            volume: Some(500.0),
            incomplete: false,
        };
        let s = session_vwap_series(&[c]);
        assert_eq!(s[0], None);
    }
}
