# AI providers

## Runtime registry

`ProviderRegistry` selects the active client from settings:

| Provider | Status |
|----------|--------|
| `ollama` | Local HTTP (`/api/generate`, `/api/tags`) |
| `gemini` | Google Gemini Developer API (`generativelanguage.googleapis.com/v1beta`) |
| `offline` | Deterministic Rust summaries only |
| `openai` | Disabled stub |

Switching uses `POST /api/ai/provider` or `PUT /api/ai/settings` and does **not** require restarting the desktop app.

## Analysis modes

| Mode | Behavior |
|------|----------|
| `offline` | Immediate deterministic agents; no LLM calls |
| `fast` (default) | One compact structured request |
| `specialist` | Triggered specialist roles only |
| `deep` | Specialists + supervisor, global budget + circuit breaker |

`POST /api/ai/analyze?mode=fast|specialist|deep|offline`

## Latency fix

Previous Deep-style sequential runs used a **60s timeout per agent**. Five failures ≈ **300s**. The orchestrator now:

1. Defaults to **fast** (single request)
2. Enforces a **global analysis budget** (`analysis_budget_seconds`, default 90)
3. Opens a **circuit breaker** after timeouts / auth / quota failures so remaining agents do not each wait another full timeout
4. Marks deterministic fallback as **`ok: false`** (not a successful generative result)
5. Propagates Ollama `num_ctx` / `num_predict` from settings (no longer hardcodes `num_predict=512` alone without `num_ctx`)

## Secrets

Gemini keys load from process env → local `.env` (dev) → Windows Credential Manager. Frontend only receives masked presence via `GET /api/ai/secrets/gemini`. Keys are never returned in API JSON, logs, installers, or CI artifacts.
