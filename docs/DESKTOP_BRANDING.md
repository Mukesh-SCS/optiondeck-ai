# Desktop branding

## Source asset

- Original (preserved): `OptionDesk AI Trading Icon.png` (1254×1254, RGB)
- Repository copy: `assets/branding/optiondesk-icon.png`
- Square working master: `assets/branding/optiondesk-icon-1024.png` (1024×1024 RGBA)

Do not replace the approved logo with a generated substitute.

## Generated Tauri icons

Generated with the official Tauri 2 CLI:

```powershell
npx --yes @tauri-apps/cli icon ../../assets/branding/optiondesk-icon-1024.png -o src-tauri/icons
```

Outputs under `apps/desktop/src-tauri/icons/` include multi-resolution `icon.ico`, `icon.png`, `32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, and `icon.icns`.

`tauri.conf.json` references these paths for the executable, Start Menu / desktop shortcut, and NSIS `installerIcon`.

## Web / README

- Favicon: `apps/web/public/favicon-32.png` and `favicon.png`
- Sidebar uses `/favicon-32.png`
- CI/release builds resolve icons via repository-relative paths only
