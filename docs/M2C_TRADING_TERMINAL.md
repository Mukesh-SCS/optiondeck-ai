# M2-C — Professional Interactive Trading Terminal

## Status

**Implemented** (frontend workspace + chart lifecycle + panels). Live options recommendations remain **blocked**.

## What shipped

### Workspace

- Dark navy desktop layout: market bar, collapsible left nav, central chart, resizable right decision panel, resizable bottom history/alerts.
- Navigation routes unfinished milestones to explicit unavailable pages (no fake features).
- Local workspace prefs (`localStorage` key `optiondesk.workspace.v1`): timeframe, overlays, panes, sizes, follow-market, drawings, alert categories.

### Chart engine (Lightweight Charts 5.3)

- Incremental updates — chart instance is not recreated on each WebSocket tick.
- `fitContent` only on first mount / timeframe change — not every refresh.
- Visible range preserved when inspecting history; optional follow-market mode.
- OHLC candlesticks, volume, EMA 9/21/50, SMA 200, session VWAP, Bollinger (backend series).
- Session / PDH-PDL / OR / immutable research plan price lines.
- Backend signal markers via `createSeriesMarkers`.
- Optional RSI / MACD panes (backend `rsi14_series` / `macd_*_series`).
- Toolbar: TF switch, overlays, drawings (horizontal line + clear), fit/reset/latest, screenshot, fullscreen.
- Crosshair OHLCV readout; America/New_York time formatting.
- Chart TF is visual-only; strategy TF shown separately (`Strat 5m`).

### Decision / research UI

- Structured decision panel (directional state, regime, CALL/PUT setups, evidence, plan, risk).
- Multi-timeframe context panel wired to `/api/market/multi-timeframe`.
- Trader Skill workflow inspector (runtime pipeline vs deferred News/Time Machine/Budget).
- Structured Ollama sections + expandable developer JSON; quantitative path continues if Ollama is down.

### History & alerts

- Signal history table from SQLite-backed `/api/signals/history` with filters.
- In-app alert center with id-based dedupe (WS, provider, Ollama, signal lifecycle).

### Backend support for panes

- `optiondesk-indicators` now emits RSI/MACD/BB/SMA200 series + session OR high/low for overlays.

## Chart vs strategy independence

- REST/WS chart candles use the selected chart timeframe.
- Research decisions / signal IDs come from the canonical 5-minute skill-engine worker.
- Changing chart TF does not mutate active plans or recalculate strategy on the wrong bar size.

## Deferred / limited

- Full trend/rectangle/measure primitives (horizontal + note stubs only).
- Browser screenshot capture uses the first canvas element (may miss multi-pane composites).
- Automated dual-browser WS soak and Yahoo failure injection require manual local runs (see `UI_TEST_REPORT.md`).
- M2-D multi-agent news orchestration and M2-E Time Machine not started.

## Verification commands

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
cd apps\web
npm run typecheck
npm run lint
npm test
npm run build
```
