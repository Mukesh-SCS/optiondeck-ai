# AI performance report

## Confirmed regression (pre-fix)

Installed build symptoms:

- Timeout setting: 60s
- Total latency ≈ **300056 ms**
- All agents: `deterministic_fallback`

Root cause: sequential specialist + supervisor calls, each waiting the full per-request timeout when Ollama was unavailable/slow, with fallback still treated as a successful (`ok`) analysis.

## Mitigations shipped

| Change | Effect |
|--------|--------|
| Default mode `fast` | One LLM round-trip for routine analysis |
| `analysis_budget_seconds` (default 90) | Hard wall clock for the whole job |
| Circuit breaker | Stop issuing more LLM calls after timeout/auth/quota |
| `ok` requires generative success | Fallback-only results are not cached as AI success |
| Ollama `num_ctx` + `num_predict` | Settings actually reach the generate payload |
| Compact Gemini/Ollama prompts | Precomputed Rust evidence only — no full candle history |

## Measured local Gemini probe

- List models: success
- `gemini-flash-latest` generateContent: completed in roughly **17s** for a tiny JSON fixture (prompt ≈65 tokens; output truncated in first probe — raise `max_output_tokens` for full agent schema)

Ollama GPU/CPU allocation was not re-benchmarked in this pass; do not claim GPU acceleration without a fresh `ollama ps` / Task Manager check on the target machine.

## Next measurements

- Warm vs cold Ollama latency for `qwen3:4b-instruct` on identical evidence fixtures
- Side-by-side Fast mode: Ollama vs Gemini token usage and JSON validity
