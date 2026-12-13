# Run OptionDesk AI desktop shell in development mode.
# Requires: Rust, Node.js, WebView2. Ollama optional.
# Usage: .\scripts\run-desktop-dev.ps1
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Push-Location (Join-Path $Root "apps\web")
if (-not (Test-Path "node_modules")) { npm ci }
Pop-Location

Push-Location (Join-Path $Root "apps\desktop")
if (-not (Test-Path "node_modules")) { npm install }
$env:OPTIONDESK_GIT_SHA = (git rev-parse --short HEAD 2>$null)
npm run dev
Pop-Location
