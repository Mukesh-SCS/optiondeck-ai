# Agent orchestration

## Roles

Technical · News · Macro · Risk · Supervisor

Inspired by TradingAgents analyst separation (Apache-2.0) without adopting LangGraph or AI-only BUY/SELL.

## Rules

- Rust owns indicators, comparisons, risk codes, signal lifecycle
- Ollama explains `numerical_evidence` and decision JSON
- Failed/rejected numerical claims → deterministic summary preferred
- Default concurrency = 1 generative request
- Quantitative engine never awaits AI
- Trigger AI on confirmed setup / material news / manual analyze — not every WS tick

## Validation

`validate_numerical_claims` rejects e.g. “RSI 49.89 above 50”.
