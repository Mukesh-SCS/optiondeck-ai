# OptionDesk AI — Implementation Plan

## Baseline (verified 2026-03-08)

- Monolithic `src/main.rs` Axum server on `127.0.0.1:8080`
- Synthetic `demo()` candles as default `/api/snapshot` source
- EMA 9/21 helpers with 3 passing unit tests
- Optional Ollama `/api/analyze` against synthetic indicators
- Static `index.html` canvas chart

## Guiding constraints

- Local-first, API-key-free market data initially (Yahoo Finance chart endpoints)
- Never fabricate live prices; label data quality honestly (`LIVE` / `DELAYED` / `HISTORICAL` / `SIMULATED` / `STALE` / `UNAVAILABLE`)
- Backend-owned polling only — browsers do not hit Yahoo directly
- No automated brokerage execution
- Preserve working EMA tests during migration
- Python is not a runtime dependency

## Phase order

### Phase 1 — Dynamic market data foundation (current)

1. Convert repo to Cargo workspace under `crates/`
2. Extract shared types into `optiondesk-core`
3. Implement `MarketDataProvider` + Yahoo adapter + simulation fixture
4. Market session calendar (America/New_York), caching, rate limits, retries
5. Backend poller + in-memory cache + WebSocket broadcast
6. REST: `/api/health`, `/api/market/snapshot`, `/api/market/candles`, `/api/market/status`
7. Keep synthetic data only via explicit `SIMULATED` mode / tests
8. Unit tests with fixtures (no live network required)

### Phase 2 — Trading terminal UI

- Vite + React + TypeScript + Tailwind in `apps/web`
- Lightweight Charts candlesticks from real backend data
- Timeframe switching, market status, provider health, WS updates

### Phase 3 — Quantitative engine

- Indicators crate (EMA/SMA/VWAP/RSI/MACD/ATR/BB/HV + price action)
- Regime classifier + six research strategies
- Signal state machine + risk guardian (deterministic)

### Phase 4 — AI intelligence

- `AiProvider` trait with Ollama live; OpenAI/Gemini stubs disabled
- News RSS ingestion
- Specialist agents with structured JSON validation

### Phase 5 — Options + paper trading

- Options provider interface + CSV/Parquet/simulated imports
- SQLite persistence, paper trades, manual Robinhood journal

### Phase 6 — Time Machine

- Historical candle replay without look-ahead bias
- Strategy evaluation reports

## Workspace layout (incremental)

Crates created when they have real code + tests — not empty placeholders.

Initial Phase 1 crates:

- `crates/core` — shared types, sessions, data quality
- `crates/market-data` — provider trait, Yahoo, cache, poller
- `crates/indicators` — EMA (migrated) + later indicators
- `crates/server` — Axum HTTP + WebSocket binary

Later phases add remaining crates from the product brief.

## Upstream references

See `docs/UPSTREAM_INTEGRATION.md`. Concepts from day-trader-skill (MIT) and TradingAgents (Apache-2.0) will be ported into Rust with attribution — only when working code and tests exist.
