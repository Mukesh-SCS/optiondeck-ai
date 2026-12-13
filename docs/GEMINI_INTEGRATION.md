# Gemini integration

## Implementation

- Native Rust client: `crates/ai-providers/src/gemini.rs`
- Auth header: `x-goog-api-key` (never put the key in query strings in app code)
- List models: `GET /v1beta/models`
- Generate: `POST /v1beta/models/{model}:generateContent` with `responseMimeType=application/json`

Unsuitable models (TTS, image, audio, robotics, embeddings, etc.) are filtered from the selector.

## Secure configuration

1. Development: `GEMINI_API_KEY` in process env or repo-root `.env` (gitignored)
2. Installed desktop: Settings → store key in OS credential manager (`PUT /api/ai/secrets/gemini`)
3. Cloud analysis requires explicit `cloud_opt_in` in AI settings

Never use `VITE_GEMINI_API_KEY`. Never bundle `.env` into Tauri resources.

## Local verification (measured)

Against the developer key on this machine (key not recorded here):

- Model list succeeded (`generateContent` models available)
- Preferred text model used for app defaults: `gemini-flash-latest`
- Structured generateContent call completed (auth OK). Prefer discovering models at runtime rather than hardcoding discontinued IDs — some listed aliases such as `gemini-2.5-flash` returned HTTP 404 for this key while `gemini-flash-latest` succeeded.

## Opt-in

Gemini remains opt-in. Market evidence sent on analyze is limited to the compact research context (symbol, indicators, validated news/economic rows). Journal, balances, and credentials are not transmitted.
