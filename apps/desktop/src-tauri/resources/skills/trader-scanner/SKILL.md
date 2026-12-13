---
name: trader-scanner
version: "1.0.0"
description: Scan SPY for deterministic strategy hits (ORB, VWAP, EMA pullback, S/R, breakout/retest, momentum, failed breakout).
required_inputs: [market_context, scanner_config]
preconditions: [market_context_valid, regular_session_for_orb_vwap]
permitted_tools: [scan_market, evaluate_opening_range, list_strategies, stable_signal_id]
dependencies: [market-context]
failure_conditions: [insufficient_bars, orb_incomplete_range, all_strategies_no_hit, data_state_blocked]
output_schema: ScanResult
---

# Trader Scanner

## Role

Run the **scanner** pass over validated `MarketContextPayload` and emit zero or more `ScanHit` records. Each hit is a **research setup** on the SPY underlying (directional bias for later options framing)—not a trade instruction. Mirrors day-trader-skill scanner strategies reimplemented in Rust.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust (`scan_market`, `opening_range`)** evaluates strategies in fixed order; scores and lifecycles are code-defined.
2. **Opening range (ORB / breakdown)**: NY regular session; default 15m OR on 5m bars; trigger = first **completed close strictly** beyond OR high/low; reject wick-only, equality, incomplete 09:30–09:40 slots.
3. **Session VWAP reclaim/rejection**: label position vs session VWAP as **detected condition**, not confirmed breakout.
4. **EMA trend pullback**: EMA9 vs EMA21 trend filter; proximity to EMA9 is conditional until confirmation bar rules fire in `trader-entry`.
5. **Support/resistance**: levels from recent swing highs/lows; breakout/retest and **failed breakout** use close-based rules.
6. **Momentum**: rate-of-change / range expansion vs ATR—deterministic thresholds from `ScannerConfig`.
7. Assign `signal_id` via `stable_signal_id(symbol, strategy_id, version, session, direction, trigger_ts)`.
8. Ollama may rank or narrate hits **only** from provided `ScanHit` JSON; no new hits or prices.

## Output schema (JSON field list)

- `scanned_at`, `symbol`, `session_id`, `data_state`
- `hits[]`: `signal_id`, `strategy_id`, `strategy_version`, `direction`, `lifecycle`, `trigger_timestamp`
- `evidence[]`, `contradictions[]`, `invalidation` (string rule)
- `underlying_price`, `price_levels[]` (`name`, `price`)
- `setup_score` (optional), `signal_expires_at`
- `scanner_meta`: config hash, strategies_evaluated

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

For each hit, explain the **strategy name**, directional bias, and invalidation text in plain language. Contrast conflicting hits using `contradictions`. Never add levels not in `price_levels` or `evidence`. Do not suggest contract size, strikes, or entries—that is `trader-entry` / `trader-risk`.

## Safety (no credentials, no orders, no bypassing risk)

- Scanner output is research-only; `live_recommendation` remains false unless separate gated pipeline says otherwise.
- No shell, no broker APIs, no option chain scraping in this skill.
- Incomplete ORB or bad data must surface as `Blocked` / empty hits, not speculative signals.