---
name: supervisor
version: "1.0.0"
description: Orchestrate market-context → scan → entry → exit → risk → budget → alerts with a single decision snapshot.
required_inputs: [orchestration_request, skill_registry, user_ai_settings]
preconditions: [all_dependency_skills_registered, symbol_SPY_default]
permitted_tools: [load_skill_manifest, run_skill_pipeline, evaluate_decision, cache_analysis_bundle]
dependencies: [market-context, trader-scanner, trader-entry, trader-exit, trader-risk, trader-budget, trader-alerts]
failure_conditions: [pipeline_stage_failed, ai_disabled, concurrency_limit, hard_risk_block]
output_schema: DecisionSnapshot
---

# Supervisor

## Role

Top-level **orchestrator** for OptionDesk AI research sessions. Runs the deterministic pipeline in order, merges outputs into `DecisionSnapshot`, and optionally requests Ollama explanations per skill—never reversing Rust math or risk BLOCK.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Pipeline order** (fixed): `market-context` → `trader-scanner` → (per selected hit) `trader-entry` → `trader-exit` → `trader-risk` → `trader-budget` → `trader-alerts`.
2. **Rust (`evaluate_decision`)** sets canonical `directional_state`, aggregate `decision`: `RESEARCH_OK` | `WAIT` | `BLOCKED`, and `live_recommendation: false` unless quotes + risk PASS + policy (still not an order).
3. Short-circuit on fatal `DataState` or scanner empty—still emit snapshot with reasons.
4. **Concurrency / cache**: respect AI settings TTL and semaphore; on failure, `decision: BLOCKED` with error string (matches `AgentOrchestrator` behavior).
5. Ollama runs **after** JSON snapshot exists; explanations are attached under `agents[]` without mutating stage outputs.
6. Single primary `signal_id` per request unless user requests multi-hit compare mode (read-only).

## Output schema (JSON field list)

- `snapshot_id`, `evaluated_at`, `symbol`, `session_id`
- `decision`, `directional_state`, `live_recommendation`
- `stages`: context, scan, entry, exit, risk, budget, alerts (embedded refs or ids)
- `primary_signal_id`, `strategy_id`, `lifecycle`
- `blockers[]`, `warnings[]`
- `agents[]` (optional): `name`, `summary`, `latency_ms`
- `data_state`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

Produce a cohesive **research brief**: regime, best-ranked setup (if any), confirmation status, invalidation, risk blockers. Cite stage JSON only. End with explicit disclaimer: not financial advice, not an order, options involve total premium risk. Never override `BLOCKED` with optimistic tone.

## Safety (no credentials, no orders, no bypassing risk)

- Supervisor cannot invoke shell, broker, or credential stores.
- Risk BLOCK stops budget reserve and alert escalation except informational BLOCK notices.
- `THIRD_PARTY_NOTICES` attribution for adapted MIT scanner/risk logic when presenting upstream lineage in docs—not in alerts.
- Human remains sole executor of any real trade.