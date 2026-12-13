# Time Machine

Status: **P2** after reliable market session + paper trading.

Replay uses the same native Rust strategy pipeline with progressive candle disclosure, isolated from live signals. No future candles. Monte Carlo only if seeded and clearly labeled as simulated frequencies, not validated probabilities.
