# Chart features (M2-C)

Package: `lightweight-charts@^5.3.0`

## Series

| Series | Source | Notes |
|--------|--------|-------|
| Candlestick OHLC | Market snapshot candles | Incomplete bars flagged by backend; not fabricated client-side |
| Volume histogram | Candle volume | Up/down coloring from candle direction |
| EMA 9 / 21 / 50 | Backend `ema*_series` | |
| SMA 200 | Backend `sma200_series` | Hidden until history sufficient |
| Session VWAP | Backend `vwap_series` | Gaps between sessions (no bridging) |
| Bollinger | Backend `bb_*_series` | Toggleable |
| RSI 14 | Backend `rsi14_series` | Separate pane |
| MACD / signal / hist | Backend `macd_*_series` | Separate pane |

## Overlays / levels

- Session open / high / low
- Previous-day high / low
- Opening-range high / low (15m session OR helper in indicators)
- Research plan entry*, invalidation*, targets* (immutable initial plan from API)
- Manual horizontal drawings (persisted; labeled Manual — never feed the engine)

## Markers

Canonical scan/signal records → `createSeriesMarkers`:

- Developing vs confirmed shapes/colors
- Invalidated / expired distinct styling
- Selection highlights by `signal_id`

Markers use **trigger_candle_time** from the strategy feed. Projecting onto a 1m chart does not imply the signal originated on a 1m bar — toolbar still shows `Strat 5m`.

## Interaction

- Zoom / pan (native LWC)
- Crosshair + OHLCV strip
- Follow-market toggle
- Fit content / reset / scroll to latest
- Fullscreen on chart workspace
- PNG export (primary canvas)

## Pane layout

Volume shares the main pane price scale (`vol`). RSI and MACD use additional pane indices; toggling panes remounts the chart once (acceptable vs leaking series).
