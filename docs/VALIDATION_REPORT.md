# Validation Report — Milestone 2-D (core)

## Commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

Frontend: `npm run typecheck && npm run lint && npm test && npm run build` — PASS.

## Test counts

| Suite | Approx |
|-------|--------|
| Prior M2-C baseline | 100–102 |
| + news-engine | ~10 |
| + grounding / reliability | + |
| **Workspace total** | **115** |

Frontend unit: **8** PASS. Clippy `-D warnings` PASS. fmt PASS.

## Decision-output regressions addressed

- RSI 49.89 vs 50 numerical claim rejection (unit tested)
- STALE allows research; UNAVAILABLE blocks research
- Expired entry aligns setup lifecycle to EXPIRED
- MTF panel reads `hour/m15/m5/m1`
- Evidence classification enum on EvidenceItem

## Live smoke (environment permitting)

- Fed monetary RSS HTTP 200 verified during development
- Full dual-browser / Ollama bake-off: see `AI_MODEL_BENCHMARK.md` (prior ~53s technical; not re-invented)

## Live options

Remain BLOCKED without verified LIVE options data.
