---
name: trader-entry
version: "1.0.0"
description: Promote scanner hits through confirmation states to underlying entry research (watch call/put/wait/blocked).
required_inputs: [market_context, scan_hit, entry_rules]
preconditions: [scan_hit_present, market_context_fresh]
permitted_tools: [evaluate_entry, read_signal_store, merge_mtf_context]
dependencies: [market-context, trader-scanner]
failure_conditions: [hit_expired, hit_invalidated, confirmation_timeout, mtf_conflict_hard_block]
output_schema: EntryState
---

# Trader Entry

## Role

Convert a single `ScanHit` into an **entry state machine** outcome for SPY options research: whether the underlying setup is merely detected, watching for confirmation, research-confirmed, plan-ready, invalidated, or blocked. Options entry framing (call vs put **watch**) is directional only—no executable option ticket.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust (`evaluate_entry`)** owns transitions among `SetupLifecycle`: `DETECTED` → `WATCHING` → `CONFIRMED_RESEARCH` → `PLAN_READY` | `INVALIDATED` | `EXPIRED` | `BLOCKED`.
2. **Confirmation** requires bar-close rules per strategy_id (e.g., ORB already confirmed at scan; VWAP strategies need reclaim/reject **close** beyond VWAP; breakout/retest needs retest hold; failed breakout needs failure close back inside range).
3. Map bullish research bias → `DirectionalState::WATCH_CALL`; bearish → `WATCH_PUT`; neutral/conflict → `WAIT` or `BLOCKED`.
4. MTF filter from `market-context`: hard-block when higher timeframe regime contradicts unless config allows counter-trend research flag.
5. Timer: `signal_expires_at` from scanner enforced; expired hits cannot reach `PLAN_READY`.
6. Ollama describes current state and what **would** confirm next—using `confirmation_checklist` from JSON only.

## Output schema (JSON field list)

- `signal_id`, `strategy_id`, `direction`, `lifecycle`, `directional_state`
- `entry_trigger_price` (underlying, from Rust), `confirmation_bar_ts`
- `confirmation_checklist[]` (rule id, satisfied bool, detail)
- `remaining_valid_seconds`, `invalidation_price` / `invalidation_rule`
- `evidence[]` (`text`, `kind`), `mtf_alignment`
- `options_research_note` (e.g., “bullish underlying → call side for downstream quote check”)
- `data_state`, `evaluated_at`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

State the lifecycle and directional_state in trader language (“watching for 5m close above OR high”) without inventing timestamps or prices. List unsatisfied checklist items. Explicitly state this is **not** approval to trade. Never output strike, expiry, premium, or contract count.

## Safety (no credentials, no orders, no bypassing risk)

- Cannot set `PLAN_READY` if `trader-risk` would BLOCK (supervisor reconciles).
- No bypass of `BLOCKED` lifecycle via LLM narrative.
- No credentials or brokerage identifiers in output.