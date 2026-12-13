# OptionDesk AI

<p align="center">
  <img src="assets/branding/optiondesk-icon-1024.png" alt="OptionDesk AI" width="128" height="128" />
</p>

Local-first SPY options **research** terminal. Rust/Axum backend + React trading chart + optional Windows desktop (Tauri 2).

**Not financial advice. No automated brokerage orders. Live options recommendations stay blocked without verified contract quotes.**

Version: **0.2.0-beta.2** (latest published tag). In-progress work targets **0.2.0-beta.3** (do not rewrite prior tags).

## Download (Windows)

GitHub Releases (prerelease): use the Actions-built NSIS installer when published.

- [Releases](https://github.com/Mukesh-SCS/optiondeck-ai/releases) (publish via `release-windows.yml` / `v*` tags)
- CI: `.github/workflows/ci.yml` · Windows release: `.github/workflows/release-windows.yml`

Requirements for the installer: Windows 11 x64, WebView2. **No Rust / Node / VS Code at runtime.**

Optional AI: local [Ollama](https://ollama.com) (`qwen3:4b-instruct`, etc.) and/or Google Gemini (opt-in cloud; API key via env / Settings credential store — never bundled).

See [docs/WINDOWS_INSTALLATION.md](docs/WINDOWS_INSTALLATION.md).

## What works now

- Yahoo Finance historical/latest SPY OHLCV (API-key-free, typically delayed)
- Backend-owned polling + in-memory cache (browsers never hit Yahoo)
- Dynamic cache freshness + research lifecycle heartbeat + per-client chart timeframes
- WebSocket `market.snapshot` updates with reconnect + revision gating
- Professional trading terminal (resizable layout, market bar, decision workspace)
- TradingView Lightweight Charts 5.3 — incremental updates, RSI/MACD panes, markers, plan levels
- Chart timeframe independent of canonical **5m** strategy feed
- EMA 9/21/50, SMA 200, session VWAP, Bollinger, OR/session levels from **Rust** series
- Deterministic research setups, immutable plans, SQLite signal history, risk guardian
- Multi-agent Ollama roles (technical / news / macro / risk / supervisor) with real news evidence
- Honest data states: `DELAYED` / `STALE` / `HISTORICAL` / `UNAVAILABLE` / `SIMULATED`
- Tauri 2 desktop shell with managed localhost backend

## Development setup

1. [Rust](https://rustup.rs)
2. [Node.js 20+](https://nodejs.org)
3. Optional [Ollama](https://ollama.com) with `qwen3:4b-instruct`

### Browser workflow

```powershell
.\scripts\preflight.ps1
.\scripts\start-market-test.ps1
# or:
cargo run -p optiondesk-server --bin optiondesk-ai
cd apps\web; npm install; npm run dev
```

### Desktop workflow

```powershell
.\scripts\run-desktop-dev.ps1
.\scripts\build-desktop.ps1
.\scripts\verify-desktop-release.ps1
```

## Tests

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
cd apps\web
npm ci
npm run typecheck
npm run lint
npm test
npm run build
```

## Configuration

- `configs/default.toml` — market poll interval, AI defaults, bind address
- AppData / `data/ai_settings.json` — runtime AI settings
- `.env.example` — optional keys for future authenticated feeds (not required)

Set `MARKET_DATA_MODE=simulated` only for explicit fixture mode (never the default).

## Docs

- `docs/DESKTOP_BUILD.md` / `docs/WINDOWS_INSTALLATION.md` / `docs/GITHUB_ACTIONS.md` / `docs/RELEASE_CHECKLIST.md`
- `docs/MONDAY_RELEASE.md` / `docs/PREFLIGHT_CHECKLIST.md` / `docs/FORWARD_TEST_PROTOCOL.md`
- `docs/PROGRESS.md` / `docs/VALIDATION_REPORT.md`
- `docs/M2C_TRADING_TERMINAL.md` / `docs/M2D_MARKET_INTELLIGENCE.md`
