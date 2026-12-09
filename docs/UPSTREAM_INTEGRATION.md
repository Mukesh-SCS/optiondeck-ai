# Upstream Integration

Concepts adapted from third-party repositories. Only rows with working Rust code and tests are marked **Integrated**.

| Original functionality | Original source | Rust implementation | Options adaptations | Status | License |
| --- | --- | --- | --- | --- | --- |
| Yahoo v8 chart fetch (query2→query1, UA, 429 backoff) | `day-trader-skill/trader-scanner/scan.py` (`yahoo_get`, `chart_path`, `parse_chart`) | `crates/market-data/src/yahoo.rs` | Underlying SPY only; no live options chain | **Integrated** | MIT (Jake Schincariol) |
| Opening-range breakout research scan | `day-trader-skill/trader-scanner` ORB logic | `crates/server/src/strategies.rs` (`opening_range_breakout`) | Maps to WATCH_CALL / WATCH_PUT research states; no broker orders | **Integrated** (simplified) | MIT |
| Risk PASS/BLOCK before execution | `day-trader-skill/trader-risk/check.py` | `crates/server/src/risk.rs` | Full premium = max loss for long options; blocks without options quotes | **Integrated** (subset) | MIT |
| Time Machine replay | `day-trader-skill/trader-timemachine` | — | Options outcome evaluation when quotes exist | Not started | MIT |
| Multi-agent debate / structured roles | `TauricResearch/TradingAgents` | `crates/ai-providers` agents + Ollama JSON schema | Options analysis agent reserved; risk never overridden by AI | Partial (technical + supervisor) | Apache-2.0 |
| News monitor | `day-trader-skill/trader-news` | — | Cite news in AI context | Not started | MIT |

## Attribution

- day-trader-skill / trader-skill: MIT © Jake Schincariol — see `THIRD_PARTY_NOTICES`
- TradingAgents: Apache License 2.0 © Tauric Research

No Python runtime dependency. Logic was reimplemented in Rust rather than vendoring Python sources.
