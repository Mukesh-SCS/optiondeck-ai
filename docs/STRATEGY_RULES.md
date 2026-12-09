# Strategy Rules (Milestone 2-B)

Strategy version: `1.0.0` (`STRATEGY_VERSION` in skill-engine).

## General

- Confirmed evaluations use **completed candles only** (evaluation clock ≥ bar end).
- Chart timeframe does not change canonical MTF (1h / 15m / 5m / optional 1m).
- No confidence percentages. Evidence lists only.
- Confirmed underlying setup is **not** a live options recommendation.

## Opening range breakout / breakdown

| Rule | Behavior |
|------|----------|
| Session | Current NY regular session only |
| Default OR | 15 minutes on 5m bars |
| Trigger | First completed close **strictly** beyond OR high/low |
| Rejected | Wick-only, equality, incomplete/missing OR slots |
| Lifecycle | Waiting / IncompleteRange / Triggered / AlreadyTriggered |

Upstream: day-trader-skill ORB @ 3d0f4ef — MIT, reimplemented.

## VWAP reclaim / rejection

- **Reclaim**: prior close below session VWAP, trigger close above.
- **Rejection**: prior close above session VWAP, trigger close below.
- Mere price position vs VWAP is **not** a confirmed breakout.

## EMA bullish / bearish pullback

- Trend: EMA9 vs EMA21 with slope.
- Requires pullback into EMA zone then resume close beyond prior bar extreme.
- EMA9>EMA21 alone is **not** a CALL entry.

## Support / resistance breakout

- Prior swing high/low lookback; confirmed on close through level after prior close on other side.

## Breakout and retest

- Earlier break, subsequent retest near level, resume close in break direction.

## Momentum continuation

- Three consecutive directional closes with body ≥ 0.8 × ATR(14).

## Failed breakout

- Probe beyond level then close back through, trapping the break attempt.

## Deferred

- Daily universe bull_flag / oversold_bounce / multi-symbol scan.

## Market regime (rules v1.0.0)

Composite of EMA alignment+slope, HH/HL or LH/LL structure, VWAP bias, ATR%, directional persistence. Never single-indicator alone.

States: `BULLISH_TREND`, `BEARISH_TREND`, `SIDEWAYS`, `HIGH_VOLATILITY`, `INSUFFICIENT_DATA`.

## Entry states

`NO_SETUP` · `DEVELOPING` · `WAITING_FOR_CONFIRMATION` · `CONFIRMED` · `INVALIDATED` · `EXPIRED`

## Decision states

`WATCH_CALL` · `WATCH_PUT` · `WAIT` · `BLOCKED`

Conflicting CALL and PUT evidence → `WAIT` with conflict explanation (no heuristic score pick).

## Exit plan geometry

- Bullish: invalidation **below** entry; targets above.
- Bearish: invalidation **above** entry; targets below.
- Methods: opening range, swing, S/R, ATR multiple.
- Underlying levels only — SPY move ≠ options return.
