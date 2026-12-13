# UI / integration test report (M2-C)

Date: **2026-12-08** (local development)

## Automated results

| Suite | Result |
|-------|--------|
| `cargo test --workspace` | **100 passed** (was 98; +2 indicator series tests) |
| `cargo clippy --workspace --all-targets -- -D warnings` | Pass |
| `cargo fmt --all -- --check` | Pass |
| `npm run typecheck` | Pass |
| `npm run lint` | Pass (oxlint) |
| `npm test` | **8 passed** (chartData, workspaceStorage, alert dedupe) |
| `npm run build` | Pass (~493 KB JS / 155 KB gzip) |

## Coverage mapping (requested M2-C cases)

| # | Case | Status |
|---|------|--------|
| 1 | Chart initialization | Covered by TradingChart mount + build |
| 2 | Dynamic candle updates | Unit: sanitize/series; runtime WS path implemented |
| 3 | Timeframe switching | Store + WS `set_timeframe`; fit on TF change only |
| 4 | Preserve zoom/pan | Logical range restore in `applyData` |
| 5 | Independent strategy TF | Chart vs `strategyTimeframe` display + feed merge logic |
| 6 | Indicator toggles | Toolbar + store persistence tests |
| 7 | Session VWAP | Backend series only (gaps preserved) |
| 8 | Opening-range overlays | Backend `or_high`/`or_low` price lines |
| 9 | Backend signal markers | `createSeriesMarkers` from snapshot signals |
| 10–11 | Bullish/bearish plan geometry | Plan price lines from `/api/trade-plans` |
| 12–13 | Invalidation / expiration viz | Marker styling by lifecycle |
| 14 | MTF panel | DecisionWorkspace MTF section |
| 15 | Missing-data states | Empty chart / Insufficient MTF / UNAVAILABLE provenance |
| 16 | WS reconnect | Exponential backoff + one REST sync on open |
| 17 | Out-of-order events | `revision` gate in `applySnapshot` |
| 18 | Alert deduplication | Unit test + `pushAlert` |
| 19 | Persistent chart settings | `workspaceStorage` tests |
| 20 | Drawing persistence | localStorage drawings array |
| 21 | Structured AI rendering | DecisionWorkspace sections |
| 22 | Ollama unavailable | Alert + structured unavailable copy |
| 23 | Provider unavailable | Snapshot error + alert |
| 24 | Historical signal inspection | Bottom history select → `selectedSignalId` |
| 25 | Independent browser prefs | Per-browser localStorage (by design) |

## Manual runtime checks (not fabricated)

These require a live Yahoo feed + optional Ollama and were **not** fully executed in this agent session:

1. Two simultaneous browsers — identical canonical decision, independent chart TF.
2. Server restart — SQLite signal history survives; UI recovers via WS reconnect.
3. Provider failure — stop network / mock Yahoo; UI shows UNAVAILABLE without synthetic candles.
4. Ollama stopped — Explain fails gracefully; decision panel still refreshes from Rust.
5. Screenshots at 1920×1080 and 1440×900 — capture from running UI when validating visually against `download.svg` mock.

### Suggested manual steps

```powershell
cargo run -p optiondesk-server
cd apps\web; npm run dev
# Open two tabs → change TF in one → confirm Strat TF / decision IDs match
# Kill server → restart → confirm signal history tab reloads
```

## Performance findings (measured)

- Production Vite build: **518 ms**, JS **492.66 kB** (gzip **154.59 kB**).
- Frontend unit tests: **~332 ms** for 8 cases.
- No invented frame-time or memory benchmarks.
