# Upstream Integration

Concepts adapted from third-party repositories. Only rows with working Rust code and tests are marked **Integrated**.

Primary reference: [day-trader-skill](https://github.com/Jakeschincariol/day-trader-skill) @ `3d0f4ef6986f4984b7c6bd46f7ff4f87744c3abd` (MIT).

Also inspected: [trader-skill](https://github.com/Jakeschincariol/trader-skill); [TradingAgents](https://github.com/TauricResearch/TradingAgents) (Apache-2.0) for agent role patterns only.

| Upstream repo | Commit | Original skill / file | Original rule | Rust implementation | SPY options changes | Tests | License |
| --- | --- | --- | --- | --- | --- | --- | --- |
| day-trader-skill | 3d0f4ef | trader-scanner / `scan.py` ORB | First completed 5m close strictly beyond OR high/low | `skill-engine/opening_range.rs` + `scanner.rs` | SPY session OR; bullish+bearish; wick rejected | ORB unit + m2b t01–t03 | MIT |
| day-trader-skill | 3d0f4ef | trader-scanner daily setups | close-only daily patterns | Deferred (universe scan) | N/A | Documented deferred | MIT |
| day-trader-skill | 3d0f4ef | trader-entry | Confirm close / freshness | `skill-engine/entry.rs` | Underlying research only; not options fill | Entry expired/confirm tests | MIT |
| day-trader-skill | 3d0f4ef | trader-exit | Structural stop / 2R targets | `skill-engine/exit.rs` | Underlying levels ≠ premium P/L | Bullish/bearish geometry tests | MIT |
| day-trader-skill | 3d0f4ef | trader-risk / `check.py` | PASS/BLOCK | `skill-engine/risk_gate.rs` + server `risk.rs` | Missing options → BLOCK live | t19–t20 | MIT |
| day-trader-skill | 3d0f4ef | trader-budget / alerts | Budget + alert dedupe | SKILL.md + signal event dedupe | Research alerts only | Signal upsert / WS hash tests | MIT |
| day-trader-skill | 3d0f4ef | trader-news / `news.py` | Yahoo RSS + SEC optional; NY time; dedupe; headlines≠facts | `news-engine` + `skills/trader-news` | SPY focus; Fed official RSS primary; no SEC UA required at startup | RSS/normalize/relevance tests | MIT |
| day-trader-skill | 3d0f4ef | timemachine | Historical replay | Deferred M2-E | — | — | MIT |
| TradingAgents | 647ae8b | analysts / graph roles | Parallel specialists then synthesis | `ai-providers` roles + SKILL.md agents; no LangGraph | Explain-only; Rust decision authoritative | grounding + schema tests | Apache-2.0 |
| OptionDesk native | — | VWAP / EMA / S/R / momentum / failed BO | Session-aware sequences | `skill-engine/scanner.rs` | SPY regular session | Scanner + decision conflict tests | MIT |

## Yahoo chart fetch (M1/M2-A)

| Original functionality | Original source | Rust implementation | Status |
| --- | --- | --- | --- |
| Yahoo v8 chart fetch | `scan.py` yahoo helpers | `crates/market-data/src/yahoo.rs` | Integrated |

## Attribution

- day-trader-skill / trader-skill: MIT © Jake Schincariol — see `THIRD_PARTY_NOTICES`
- TradingAgents: Apache License 2.0 © Tauric Research

No Python or Claude Code production runtime dependency. Logic was reimplemented in Rust.
