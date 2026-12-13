# M2-D — Market News, Economic Calendar & Multi-Agent Intelligence

## Status

**In progress / core path implemented** for news ingestion, calendar seed, numerical grounding, News + AI pages, and decision-output fixes.

## Implemented

- `crates/news-engine` — RSS parse, normalize/dedupe, SPY relevance, SQLite store, Fed + Yahoo providers, FOMC calendar seed, ICS parser
- Numerical evidence + RSI 49.89 vs 50 claim rejection (`ai-providers/grounding.rs`)
- STALE ≠ provider outage; expired setup lifecycle alignment (prior fix)
- MTF UI maps `hour/m15/m5/m1` slices with unavailable reasons
- REST: `/api/news`, `/api/news/refresh`, `/api/news/{id}`, `/api/economic-calendar`, `/api/intelligence/current`, `/api/ai/agents`
- Frontend: Market News page, AI Intelligence workspace
- Skills: `trader-news`, `technical-agent`, `news-agent`, `macro-agent`, `risk-agent`

## Upstream

| Repo | Commit | Use |
|------|--------|-----|
| day-trader-skill | `3d0f4ef…` | trader-news rules (headlines≠facts, NY time, dedupe) |
| TradingAgents | `647ae8b…` | role separation (technical/news/macro/risk/supervisor) — no LangGraph runtime |

## Deferred / limited

- Full BLS ICS live scrape + BEA HTML parsing automation
- Embeddinggemma semantic retrieval storage
- Multi-agent sequential runs on every event (default remains selective technical)
- Chart economic markers
- Full Ollama model bake-off numbers (document when measured live)

## Live options

Remain **BLOCKED** without verified LIVE contract data.
