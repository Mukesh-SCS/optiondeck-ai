---
name: trader-risk
version: "1.0.0"
description: Deterministic PASS/BLOCK gate for SPY options research using premium exposure, limits, and quote quality.
required_inputs: [risk_request, entry_state, optional_exit_plan]
preconditions: [numeric_limits_configured, entry_state_lifecycle_known]
permitted_tools: [evaluate_risk, evaluate_live_eligibility, read_risk_settings]
dependencies: [market-context, trader-entry]
failure_conditions: [missing_options_quotes, quote_stale, spread_too_wide, exposure_exceeded, daily_loss_breach]
output_schema: RiskDecision
---

# Trader Risk

## Role

Independent **risk guardian** (mirrors day-trader-skill `trader-risk/check.py`). Returns `PASS` or `BLOCK` for whether research may escalate to “plan-ready with quotes” or live-eligibility flags. Long options: **max loss = full premium**; stops are not guaranteed.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust (`risk::evaluate`, `risk_gate::evaluate_live_eligibility`)** computes all decisions; reasons are exhaustive lists.
2. **BLOCK** when: `options_quotes_available == false`, invalid premium, `contracts < 1`, `max_loss_premium > max_premium_exposure`, max loss > account balance, open position cap, daily realized PnL ≤ −daily_loss_limit, spread > max_spread, quote age > max_quote_age, market session closed for new entries (per policy).
3. `max_loss_premium = premium_per_share × 100 × contracts` (deterministic).
4. AI bundle default: `decision: BLOCKED` when quotes unverified—this skill does not override短板.
5. PASS means **gates cleared for research labeling only**, not broker approval.
6. Ollama may restate `reasons[]` and `side_note`; cannot flip `approved`.

## Output schema (JSON field list)

- `approved` (bool), `decision`: `PASS` | `BLOCK`
- `reasons[]`, `max_loss_premium`, `side_note`
- `live_eligibility` (optional): eligible bool, blockers[]
- `inputs_echo`: exposure caps used (no secrets)
- `evaluated_at`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

If BLOCKED, lead with the first hard reason from `reasons`. Explain premium risk in education tone. Never invent bid/ask, premium, or account balance. Never say “approved to buy” even on PASS—say “risk checks passed for configured research thresholds.”

## Safety (no credentials, no orders, no bypassing risk)

- Do not read or echo API keys, account numbers, or tokens.
- LLM cannot set `approved: true` without Rust evaluation.
- No workarounds for missing quotes (“use last guess premium”).
- Cannot disable daily loss or exposure limits via narrative.