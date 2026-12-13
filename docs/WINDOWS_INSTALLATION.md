# Windows installation

## Requirements

- Windows 11 x64
- Microsoft Edge WebView2 Runtime (installer can bootstrap if missing)
- Optional: [Ollama](https://ollama.com) with model `qwen3:4b-instruct`

No Rust, Node.js, Vite or VS Code is required at runtime.

## Install

1. Download `OptionDesk-AI_*_x64-setup.exe` from GitHub Releases (prerelease).
2. Verify SHA-256 against `SHA256SUMS.txt`.
3. Run the per-user NSIS installer.
4. Launch **OptionDesk AI** from the Start menu.

## First launch

1. Startup screen reports data directory, config, SQLite, backend health and Ollama detection.
2. Trading terminal loads from the managed localhost backend.
3. If Ollama is down, charts and research continue; AI status shows unavailable.

## Data location

`%APPDATA%\ai.optiondesk.desktop\`

Upgrades preserve this directory. Uninstall keeps user data by default.

## Uninstall

Use Windows **Apps & features**. User research DBs and journals remain unless you delete the AppData folder manually.

## Limitations

- Yahoo Finance quotes are delayed/unofficial.
- Not a brokerage. No automated Robinhood orders.
- Not production-ready for real-money trading.
- Installer may be unsigned in early betas — SmartScreen warnings are expected.
