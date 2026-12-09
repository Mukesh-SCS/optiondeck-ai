# Data Quality & Session Semantics

## Session clock

- Timezone: `America/New_York` (DST-aware via `chrono-tz`)
- Calendar version: `2026.1` (`crates/core/src/calendar.rs`)
- Regular equity hours: 09:30–16:00 ET (13:00 ET early close days)
- Extended hours tracked separately for status display; **session VWAP and ORB use regular session only**

## Session VWAP

- Accumulates typical price × volume from the NY regular-session open
- Resets when the NY session key (`YYYY-MM-DD`) changes
- Non-regular bars → `None` in `vwap_series` (no cross-session line bridge)
- Latest scalar `vwap` is the last non-`None` value of the current session

## Opening range

- Uses **current** regular session only (not the head of a multi-day download)
- Default: 15 minutes on 5-minute bars → 09:30, 09:35, 09:40 opens required
- Breakout requires a **completed** candle with close **strictly** above/below OR high/low
- Wick-only and equality do not trigger
- Missing / incomplete OR candles → `IncompleteRange`

## Quotes

- Session open/high/low derived from current regular-session candles
- Previous session high/low from the prior complete regular session key
- Yahoo free data remains delayed; never labeled `LIVE`
