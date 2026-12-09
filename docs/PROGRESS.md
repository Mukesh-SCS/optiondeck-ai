# OptionDesk AI — Progress

## Status overview

| Phase / WP | Name | Status |
|------------|------|--------|
| M1 | Dynamic market data + chart terminal | Complete |
| M2-A | Critical quantitative fixes | **Complete** |
| M2-B | Native Trader Skill workflow | **Complete** |
| M2-C | Dashboard upgrades | Partial (backend series on chart) |
| M2-D | News + AI orchestration | Not started |
| M2-E | Time Machine | Not started |

## M2-B baseline (before changes)

- `cargo test --workspace` — PASS (M2-A suite)

## M2-B delivered

### Native skill architecture

- `skills/*/SKILL.md` — market-context, trader-scanner/entry/exit/risk/budget/alerts, supervisor
- `crates/skill-engine` — typed registry, scanner, MTF, regime, entry, exit, SQLite signals, decision, risk gate, pipeline
- SKILL.md guides Ollama only; deterministic Rust owns calculations
- No shell/broker/credential tools permitted in skill definitions

### Strategies implemented

- Opening range breakout / breakdown (strict completed close)
- VWAP reclaim / rejection (sequence-based, not mere position)
- EMA bullish / bearish pullback (trend + pullback + resume)
- Support / resistance breakout
- Breakout and retest
- Momentum continuation
- Failed breakout

### Deferred strategies

- Daily universe / bull_flag / oversold_bounce (multi-symbol Yahoo spark) — M2-C+
- News skill and Time Machine workflows — M2-D / M2-E

### Persistence

- SQLite via rusqlite: `research_signals` + `signal_events`
- Stable SHA-256 signal IDs (symbol|strategy|version|session|direction|trigger)
- Deduplicated upserts across polling cycles

### API

- `GET /api/skills`, `/api/skills/status`
- `GET /api/scanner/results`, `/api/market/regime`, `/api/market/multi-timeframe`
- `GET /api/signals/current|history|:id`
- `GET /api/trade-plans`, `/api/decision/current`, `/api/risk/status`
- WebSocket research events with content-hash dedupe

### Frontend

- Right panel: decision, regime, CALL/PUT setups, confirmation, evidence, plan levels, risk reasons, skill workflow strip, Ollama explain + expandable JSON

## Known limitations

- Options quotes still unavailable → live options always BLOCKED
- Chart redesign / drawing tools deferred to M2-C
- News + Time Machine not implemented
- Persistence uses rusqlite (bundled SQLite); SQLx migration optional later
- Analysis cache identity improvements partially via deterministic payload + model in AI settings path

## Remaining milestones

- M2-C chart/dashboard upgrades
- M2-D news intelligence + richer multi-agent orchestration
- M2-E Time Machine
- Options analytics + brokerage (later)
