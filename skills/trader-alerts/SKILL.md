---
name: trader-alerts
version: "1.0.0"
description: Emit deduplicated user alerts for scan hits, entry transitions, risk blocks, and plan invalidations.
required_inputs: [event_envelope, alert_policy, dedupe_store]
preconditions: [signal_id_present, policy_enabled]
permitted_tools: [dedupe_alert, format_alert, read_alert_history, enqueue_notification]
dependencies: [trader-scanner, trader-entry, trader-exit, trader-risk]
failure_conditions: [duplicate_suppressed, policy_muted, channel_disabled]
output_schema: AlertEnvelope
---

# Trader Alerts

## Role

Turn pipeline events into **alerts** with stable deduplication (same `signal_id` + `event_type` within TTL does not spam). Mirrors day-trader alert hygiene: one ORB trigger per session, re-alerts only on lifecycle change or material price level breach.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust** computes dedupe key: `hash(signal_id, event_type, severity, session_id)`.
2. **Emit** on: new `ScanHit`, lifecycle transition (`WATCHING` → `CONFIRMED_RESEARCH`), `RiskDecision` BLOCK with new reason class, invalidation touch, budget block, supervisor halt.
3. **Suppress** duplicate within `dedupe_ttl_seconds`; escalate severity only if strictly higher (info → warning → critical).
4. **No alert** on pure Ollama re-runs without new deterministic facts.
5. Optional `explain_text` from Ollama attached as non-authoritative `narration` field—must not change `facts` block.
6. Channels (UI toast, webhook stub) are allowlisted in `alert_policy`; no arbitrary URLs from model.

## Output schema (JSON field list)

- `alert_id`, `dedupe_key`, `emitted_at`
- `signal_id`, `strategy_id`, `event_type`, `severity`
- `title`, `facts` (structured key/values from engine)
- `narration` (optional LLM summary)
- `suppressed` (bool), `suppression_reason`
- `channel_targets[]`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

If generating `narration`, restate `facts` only—short headline + one sentence context. No new prices, no trade calls. Mark uncertainty when `data_state` ≠ OK.

## Safety (no credentials, no orders, no bypassing risk)

- Alerts must not contain secrets or brokerage auth links.
- Critical severity cannot mean “execute now”—wording is informational for research.
- Deduplication cannot be disabled by model output.
- No broker order side effects in notification handlers.