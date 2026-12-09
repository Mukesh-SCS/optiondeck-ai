---
name: market-context
version: "1.0.0"
description: Assemble validated SPY underlying context (session, candles, indicators, data quality) for downstream research skills.
required_inputs: [symbol, timeframe, session_key]
preconditions: [symbol_must_be_SPY_or_allowed_etf, rust_engine_available]
permitted_tools: [fetch_candles, fetch_indicators, classify_data_state, read_settings]
dependencies: []
failure_conditions: [no_candles, stale_data_beyond_ttl, invalid_session, provider_error]
output_schema: MarketContextPayload
---

# Market Context

## Role

Build a single authoritative **market context** object for SPY options **research**. Consolidate regular-session candles, extended-hours metadata, indicator snapshots (EMA9/21, session VWAP, ATR14), regime hints, and `DataState`. Downstream skills must not re-fetch or reinterpret raw OHLC independently.

## Execution rules (deterministic Rust owns calculations; Ollama only explains)

1. **Rust (`optiondesk-skill-engine::mtf`, `regime`, `market-data`)** loads candles, computes indicators, and sets `evaluated_at` with wall-clock vs evaluation-clock separation.
2. Regular session only for ORB and session VWAP fields; extended hours may appear in metadata but not drive those series.
3. Reject or mark degraded context when candle gaps, incomplete OR slots, or `DataState` is not `OK` / `DELAYED` per policy.
4. **Ollama** receives the serialized payload only; it never recomputes VWAP, EMA, or session boundaries.
5. Default symbol scope: **SPY**; other ETFs only when explicitly allowlisted in settings.

## Output schema (JSON field list)

- `symbol`, `timeframe`, `session_id`, `price`, `last_bar_ts`
- `data_state`, `evaluated_at` (`wall_clock`, `evaluation_clock`, `data_state`)
- `candles_regular` (OHLCV, bounded window)
- `indicators`: `ema9`, `ema21`, `vwap_session`, `atr14`
- `regime`: `BULLISH_TREND` | `BEARISH_TREND` | `SIDEWAYS` | `HIGH_VOLATILITY` | `INSUFFICIENT_DATA`
- `multi_timeframe_summary` (optional aligned higher-TF bias)
- `warnings[]`, `source_attribution`

## Ollama reasoning instructions (explain only, never invent prices/entries/approve trades)

Summarize what the context **already contains**: trend vs chop, distance to session VWAP, data quality caveats, and whether the session clock supports intraday strategies. Use only numeric fields from the payload. Do not quote option premiums, strikes, or “buy/sell” language. If fields are missing, say analysis is limited—do not fill gaps with assumed prices.

## Safety (no credentials, no orders, no bypassing risk)

- No API keys, brokerage tokens, or `.env` contents in prompts or logs.
- No order placement, paper or live; context is read-only market data.
- Do not upgrade `DataState` or hide staleness to please downstream skills.
- SPY underlying research only unless configuration explicitly expands scope.