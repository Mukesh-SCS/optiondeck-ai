---
name: trader-exit
version: "1.0.0"
description: Build underlying exit and invalidation plans tied to entry state (targets, stop logic, time stop).
required_inputs: [market_context, entry_state, exit_template]
preconditions: [entry_state_plan_ready_or_confirmed, invalidation_rule_present]
permitted_tools: [build_underlying_plan, evaluate_atr_stops, read_price_levels]
dependencies: [trader-entry]
failure_conditions: [entry_invalidated, missing_atr_for_vol_template, plan_build_error]
output_schema: UnderlyingTradePlan
---

# Trader Exit

## Role

Produce an **underlying trade plan** for research: profit objective zones, structural invalidation, optional ATR-based stop distance, and session/time stops. For SPY options research, the plan describes **when the thesis dies** on the underlying—downstream risk maps premium loss separately.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust (`build_underlying_plan`)** computes levels from entry trigger, scanner `invalidation`, S/R `price_levels`, and `atr14`.
2. **Invalidation** must match scanner/entry rules (e.g., “close back below VWAP”, “lose OR high on 5m close”, “failed retest low”).
3. **Targets**: T1 at nearest structural level or fixed R-multiple of risk distance—configured per `exit_template`; no discretionary LLM targets.
4. **Time stop**: flatten research plan after `max_hold_minutes` or at session segment boundary (e.g., no new ORB hold past midday if configured).
5. Options note field: remind that option theta/decay is **not** modeled in underlying stops unless quote layer provides greek snapshot (still no trade).
6. Ollama summarizes plan geometry only from JSON numbers.

## Output schema (JSON field list)

- `signal_id`, `plan_id`, `direction`
- `entry_reference_price`, `risk_distance` (underlying points)
- `targets[]` (`name`, `price`, `r_multiple`)
- `invalidation` (`rule`, `price`, `bar_timeframe`)
- `time_stop_at` (ISO timestamp or session event)
- `trail_rule` (optional, deterministic spec)
- `checklist_exit[]` (partial profit / move stop events)
- `disclaimer`: underlying plan ≠ guaranteed option stop
- `evaluated_at`, `data_state`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

Walk through invalidation first, then targets, in plain English. Emphasize thesis failure vs “take profit” as research labels. Do not suggest rolling options, hedging, or sizes. If `risk_distance` is null, say the plan is incomplete—do not estimate.

## Safety (no credentials, no orders, no bypassing risk)

- Plans do not authorize live exits or broker bracket orders.
- Never soften invalidation to keep a narrative bullish/bearish.
- No order types (market/limit/stop) as actionable instructions—research framing only.