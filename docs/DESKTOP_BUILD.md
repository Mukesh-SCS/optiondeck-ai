# Desktop build (Tauri 2)

OptionDesk AI ships a Windows 11 x64 desktop shell that embeds the same Rust research backend used by the browser workflow.

## Architecture

- UI: existing React app in `apps/web`
- Shell: Tauri 2 in `apps/desktop/src-tauri`
- Backend: `optiondesk-server` library started in-process on `127.0.0.1:<ephemeral>`
- Data: `%APPDATA%\ai.optiondesk.desktop\` (signals, news, AI settings, logs)
- Bundled resources: skills, default config, built frontend, license notices

Ollama is optional. Charts, deterministic strategies and risk gating run without it.

## Prerequisites (developers only)

- Rust stable (MSVC)
- Node.js 22+
- WebView2 (Windows 11 usually includes it)
- Optional: Ollama with `qwen3:4b-instruct`

End users of the NSIS installer do **not** need Rust, Node.js or VS Code.

## Commands

```powershell
# Dev shell
.\scripts\run-desktop-dev.ps1

# Production NSIS installer
.\scripts\build-desktop.ps1

# Verify artifact
.\scripts\verify-desktop-release.ps1
```

Installer output (verified locally 2026-12-12):

- `OptionDesk AI_0.2.0-beta.1_x64-setup.exe` (~4.91 MiB)
- SHA-256: `b69bd0a52cc4fc949590832c06aae821326c543bb43c8b41b0ee400249d14cf8`
- Copied under `dist-release/` after `npm run build:nsis` in `apps/desktop`

Search paths vary with `CARGO_TARGET_DIR`; use `.\scripts\verify-desktop-release.ps1`.

## Notes

- Unsigned personal-beta installers are acceptable; do not disable Windows Defender/SmartScreen.
- Live options recommendations remain blocked without verified eligibility.
- Do not bundle API keys, personal journals or live SQLite user DBs into the installer.
