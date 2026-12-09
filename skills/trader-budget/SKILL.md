---
name: trader-budget
version: "1.0.0"
description: Track paper/research budget consumption against risk PASS and open premium exposure.
required_inputs: [risk_decision, budget_ledger, proposed_premium_total]
preconditions: [risk_decision_present, ledger_synced]
permitted_tools: [read_budget_ledger, apply_budget_delta, summarize_exposure]
dependencies: [trader-risk]
failure_conditions: [ledger_corrupt, would_exceed_daily_budget, would_exceed_total_cap]
output_schema: BudgetSnapshot
---

# Trader Budget

## Role

Maintain **research budget** accounting: daily and rolling premium allocation, reserved vs spent on paper positions, and remaining headroom after a `RiskDecision`. Supports disciplined SPY options **simulation**—not live ledger sync unless explicitly integrated later.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust** updates ledger only when supervisor commits a research event (paper reserve), never from Ollama text.
2. On `RiskDecision.BLOCK`, budget **does not** increase reserved exposure; snapshot still reports current utilization.
3. Fields tracked: `daily_budget_cap`, `daily_used`, `open_reserved_premium`, `max_concurrent_trades`, `session_id`.
4. Proposed trade increments `proposed_premium_total` only if risk PASS and budget headroom ≥ proposed.
5. Release reserved premium on invalidated/expired signals per `signal_id` lifecycle hooks.
6. Fees optional flat per contract from settings—deterministic addition to spent.

## Output schema (JSON field list)

- `session_id`, `as_of`
- `daily_cap`, `daily_used`, `daily_remaining`
- `open_reserved_premium`, `open_count`
- `proposed_allocation`, `proposed_allowed` (bool), `block_reasons[]`
- `positions_research[]` (`signal_id`, `reserved_premium`, `state`)
- `currency`: `USD`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

Describe utilization (“62% of daily research cap used”) using only snapshot numbers. If `proposed_allowed` is false, cite `block_reasons`. Do not suggest increasing caps or “just this once” overrides.

## Safety (no credentials, no orders, no bypassing risk)

- Budget overrides require human config change, not model persuasion.
- No linkage to real brokerage cash balances without explicit labeled integration.
- No shell or file writes to ledger from LLM path.