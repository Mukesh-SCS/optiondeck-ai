# M2-B.1 Reliability Audit

## 1. Chart TF vs strategy TF

| Field | Detail |
|-------|--------|
| Defect | `ensure_research` / WS used chart TF with `bar_minutes(tf).max(5)`, mislabeling 1m as 5m |
| Source | `server/routes.rs` `ensure_research`, WS handler |
| Root cause | Global poller timeframe mutated by chart; strategy bar size derived from UI |
| Fix | Canonical `CANONICAL_SETUP_MINUTES=5`; poller always refreshes M5 strategy feed; chart uses `set_chart_timeframe` / `refresh_chart`; GET research is read-only snapshot |
| Test | `m2b1_reliability::chart_tf_independence_same_decision`, `one_minute_never_mislabeled_as_five` |
| Result | PASS |

## 2. Candle completion clocks

| Field | Detail |
|-------|--------|
| Defect | Ignored `incomplete`; evaluation clock advanced to bar end manufacturing completion |
| Source | `scanner::completed_candles_only`, `research::evaluate` |
| Root cause | Close-time inequality alone; clock = last.open + duration |
| Fix | `clocks.rs`: wall vs evaluation clocks; `is_candle_complete` requires `!incomplete` and close ≤ eval clock; research uses `EvaluationClocks::live/historical` |
| Test | `explicit_incomplete_rejected`, `no_artificial_clock_advancement` |
| Result | PASS |

## 3. MTF aggregation

| Field | Detail |
|-------|--------|
| Defect | Positional chunking; silent zero volume; shortened EMA; aligned bias without HTF |
| Source | `mtf::aggregate_completed`, `slice_from` |
| Fix | Session-bucket aggregation with missing/duplicate/incomplete/cross-session rejects; volume `None` if any missing; EMA21 required (no shorten); aligned bias only when 1h+15m+5m present |
| Test | `no_cross_session_aggregation`, `missing_constituent_rejected`, mtf unit tests |
| Result | PASS |

## 4. Entry confirmation

| Field | Detail |
|-------|--------|
| Defect | HTF missing only noted; invalidation not checked; old setups reconfirmable |
| Source | `entry::evaluate_entry` |
| Fix | Required HTF blocks confirmation; structural invalidation vs last completed close; explicit Expired/Invalidated/Waiting states |
| Test | `missing_htf_blocks_confirmation` |
| Result | PASS |

## 5. Signal lifecycle reconcile

| Field | Detail |
|-------|--------|
| Defect | Hits upserted; no active reconcile; GET mutated DB; events non-atomic |
| Source | `pipeline.rs`, `signals.rs`, routes |
| Fix | `reconcile_signals` on worker path; atomic `upsert_signal_atomic`; terminal non-regress; GET `persist: false` / snapshot-only; worker publishes transitions once with seq |
| Test | `pipeline_invalidation_and_expiration_e2e`, `terminal_cannot_regress`, `rest_read_persist_false_does_not_require_store` |
| Result | PASS |

## 6. Exit plans

| Field | Detail |
|-------|--------|
| Defect | Plans for unconfirmed; expiration extended each eval; post-trigger geometry |
| Source | `exit.rs`, `pipeline.rs` |
| Fix | Plans only if `EntryState::Confirmed`; expiration = trigger+6h frozen; geometry from as-of trigger history |
| Test | `immutable_plan_expiration_from_trigger`, `no_plan_without_confirmed_entry` |
| Result | PASS |

## 7. Canonical strategy engine

| Field | Detail |
|-------|--------|
| Defect | Dual logic in `server/strategies.rs` and skill-engine |
| Fix | Routes use skill-engine snapshot only; legacy `strategies.rs` retained as dead compatibility adapter (`allow(dead_code)`) |
| Test | Canonical decision embedded in market_snapshot / decision/current |
| Result | PASS (compile) |

## 8. Central research worker

| Field | Detail |
|-------|--------|
| Defect | Evaluate per REST/WS client |
| Fix | `spawn_research_worker` on M5 snapshots; broadcast `ResearchEvent` with seq; WS forwards research channel; chart TF changes do not evaluate |
| Test | Architecture + `rest_read_persist_false`; multi-client broadcast via shared seq log |
| Result | PASS |

## 9. Risk guardian

| Field | Detail |
|-------|--------|
| Defect | Delayed data could still look “eligible” paths; client booleans trusted |
| Fix | LIVE provenance required; Delayed/Historical/Simulated/Stale blocked; negative age; missing premium; `/api/risk/check` marks client flags non-authoritative |
| Test | `delayed_and_historical_block_live`, `negative_quote_age_and_missing_premium` |
| Result | PASS |

## 10. Skill registry

| Field | Detail |
|-------|--------|
| Defect | Silent empty registry on failure |
| Fix | `load_production` required skills; duplicate name reject; cycle DFS; content hash; refuse server start without valid registry |
| Test | `skill_production_validation` |
| Result | PASS |

## 11. Ollama cache identity

| Field | Detail |
|-------|--------|
| Defect | Key = symbol/tf/price/state only |
| Fix | SHA-256 over provider, model, settings, context fields including regime/signals/news |
| Test | `ai_cache_key_changes_with_model` |
| Result | PASS |

## Remaining limitations

- Multi-browser runtime soak not automated (manual recommended).
- Legacy `strategies.rs` still in tree unused by routes.
- Yahoo free feed remains DELAYED → live options always blocked (by design this milestone).
- Partial early-close session buckets skipped when constituents missing (conservative).
