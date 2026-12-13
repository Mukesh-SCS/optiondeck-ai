# Settings architecture

## Persistence

Desktop ports are ephemeral. Workspace preferences must not rely on browser `localStorage` alone (origin includes the port).

Load order:

1. `GET /api/workspace` → `{data_dir}/workspace_prefs.json` (AppData on installed builds)
2. Fallback: `localStorage` key `optiondesk.workspace.v1`

Saves write both localStorage and `PUT /api/workspace`.

AI runtime settings remain in `{data_dir}/ai_settings.json` via `SharedAiSettings`.

Gemini API keys are never stored in workspace JSON; they use env / `.env` / OS credential manager.

## Sections

| Section | Behavior |
|---------|----------|
| General | Instrument, startup page, timezone, chart TF, maximize preference |
| Appearance | Theme, density, font scale, sidebar |
| Market Data | Provider health (Yahoo); authenticated feeds not configured |
| AI Providers | Ollama / Gemini / offline switch, models, secure key store |
| AI Performance | Readout of mode/timeouts/budget (edit via AI Providers) |
| Agent Management | Role overview; execution via AI Intelligence modes |
| Trading and Risk | Research mode locked; live execution disabled |
| Notifications | Alert preference toggles |
| Storage | Data dir, sizes, clear AI cache only |
| Diagnostics | Sanitized JSON export (no raw keys/tokens) |
| About | Version, icon, private-repo update note |

## Security

- Loopback Host required
- Origin allowlist
- Session token required for mutating APIs, WebSocket, `/api/workspace`, and `/api/ai/secrets/*`
- CORS allows DELETE for credential clear
