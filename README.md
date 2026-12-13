# OptionDesk AI

Local-first SPY options **research** terminal. Rust/Axum backend + React trading chart.

**Not financial advice. No automated brokerage orders. Live options recommendations stay blocked without verified contract quotes.**

## What works now

- Yahoo Finance historical/latest SPY OHLCV (API-key-free, typically delayed)
- Backend-owned polling + in-memory cache (browsers never hit Yahoo)
- WebSocket `market.snapshot` updates with reconnect + revision gating
- Professional trading terminal (resizable layout, market bar, decision workspace)
- TradingView Lightweight Charts 5.3 — incremental updates, RSI/MACD panes, markers, plan levels
- Chart timeframe independent of canonical **5m** strategy feed
- EMA 9/21/50, SMA 200, session VWAP, Bollinger, OR/session levels from **Rust** series
- Deterministic research setups, immutable plans, SQLite signal history, risk guardian
- Trader Skill workflow inspector + structured Ollama explanations
- In-app alerts + local workspace persistence (drawings, overlays, pane sizes)
- Market news ingestion (Fed RSS + Yahoo SPY), economic calendar seed, News + AI Intelligence pages
- Numerical AI grounding (rejects false indicator comparisons); multi-agent role skills
- Honest data states: `DELAYED` / `STALE` / `HISTORICAL` / `UNAVAILABLE` / `SIMULATED` (never silent synthetic fallback)

## Prerequisites (Windows / PowerShell)

1. [Rust](https://rustup.rs)
2. [Node.js 20+](https://nodejs.org)
3. [Ollama](https://ollama.com) with `qwen3:4b-instruct` (already sufficient)

## Run

```powershell
# Terminal 1 — API + poller
cargo run -p optiondesk-server

# Terminal 2 — UI (dev)
cd apps\web
npm install
npm run dev
```

Open http://127.0.0.1:5173 (proxies API/WS to :8080).

Or serve the built UI from the Rust server after `npm run build` in `apps/web` (static files from `apps/web/dist`).

## Tests

```powershell
cargo test --workspace
cd apps\web
npm run typecheck
npm run lint
npm test
npm run build
```

## Configuration

- `configs/default.toml` — market poll interval, AI defaults, bind address
- `data/ai_settings.json` — runtime AI settings (model switch without restart)
- `.env.example` — optional keys for future OpenAI/Gemini/authenticated feeds

Set `MARKET_DATA_MODE=simulated` only for explicit fixture mode (never the default).

## Docs

- `docs/IMPLEMENTATION_PLAN.md`
- `docs/PROGRESS.md`
- `docs/M2C_TRADING_TERMINAL.md`
- `docs/M2D_MARKET_INTELLIGENCE.md`
- `docs/NEWS_PROVIDERS.md`
- `docs/ECONOMIC_CALENDAR.md`
- `docs/AGENT_ORCHESTRATION.md`
- `docs/AI_MODEL_BENCHMARK.md`
- `docs/FRONTEND_ARCHITECTURE.md`
- `docs/CHART_FEATURES.md`
- `docs/UI_TEST_REPORT.md`
- `docs/VALIDATION_REPORT.md`
- `docs/UPSTREAM_INTEGRATION.md`
