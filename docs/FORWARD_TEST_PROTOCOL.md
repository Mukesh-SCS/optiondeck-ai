# Forward-test protocol

During a live market session:

1. Start via `.\scripts\start-market-test.ps1` or the desktop app.
2. Do not enable simulated market mode.
3. Record: feed age, provider errors, signal create/invalidate/expire, AI latency, risk rejects, paper fills (when available).
4. Never rewrite a prediction after the fact to match price.
5. Produce an end-of-session report (session date, candles observed/missing, outages, signal counts, paper outcomes, AI latency, limitations).

Distinguish directional research metrics from simulated option P&L.
