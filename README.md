# OptionDesk AI

Local-first SPY options **research** terminal. Rust/Axum backend + React trading chart.

**Not financial advice. No automated brokerage orders. Live options recommendations stay blocked without verified contract quotes.**

## What works now

- Yahoo Finance historical/latest SPY OHLCV (API-key-free, typically delayed)
- Backend-owned polling + in-memory cache (browsers never hit Yahoo)
- WebSocket `market.snapshot` updates
- React terminal with TradingView Lightweight Charts (1m–1D)
- EMA 9/21/50, VWAP, RSI, MACD, volume overlays from real candles
- Deterministic bullish/bearish research setups + risk guardian
- Ollama (`qwen3:4b-instruct` default) analyzing **validated** snapshots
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
- `docs/UPSTREAM_INTEGRATION.md`
