# Monday Market Testing Release — 0.2.0-beta.2

Target session: **Monday, December 14, 2026**.

Tag `v0.2.0-beta.1` remains as-is (GHA failed at checkout on SHA-256 repo). Use **v0.2.0-beta.2** after these P0 fixes.

## Startup

```powershell
.\scripts\preflight.ps1
.\scripts\start-market-test.ps1
# Desktop alternative:
.\scripts\build-desktop.ps1
```

Backend: `http://127.0.0.1:8080` (browser) or ephemeral loopback (desktop).

## Implemented for P0

- Dynamic market-cache freshness (exchange age; Yahoo never LIVE)
- Research worker lifecycle heartbeat + broadcast lag resync
- Per-client chart timeframe subscriptions; canonical 5m strategy
- Concurrent supporting TF polling with measured M5 interval
- Multi-agent execution (technical/news/macro/risk/supervisor) with selective triggers
- AI context uses canonical 5m + SQLite news evidence (not skill text as headlines)
- FOMC seed uses `PastScheduledUnverified` instead of fake Released
- Tauri 2 desktop packaging + GitHub Actions CI/release workflows
- Startup / preflight scripts

## Provider limitations

- Yahoo is delayed/unofficial; polling ≠ real-time latency
- Ollama optional; default model `qwen3:4b-instruct`
- Live options recommendations blocked
- No brokerage credentials or automated orders

## Known gaps (P1–P3)

- Full paper-trading ledger / options chain UI may still be partial
- Time Machine / Strategy Lab prioritized after P0/P1
- GitHub Actions installer path must be confirmed by an actual workflow run — do not invent success

## Manual Monday checks

1. Observe SPY session with honest DELAYED/STALE labels
2. Confirm signals expire/invalidate across session boundaries
3. Run AI analyze with/without Ollama
4. Confirm news evidence IDs appear in AI context when SQLite has rows
5. If using desktop: install NSIS build, restart, confirm AppData persistence
