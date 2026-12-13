# Sync bundled resources into apps/desktop/src-tauri/resources for Tauri packaging.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

$Res = Join-Path $Root "apps\desktop\src-tauri\resources"
New-Item -ItemType Directory -Force -Path "$Res\configs", "$Res\skills", "$Res\web" | Out-Null

Copy-Item -Force (Join-Path $Root "configs\default.toml") "$Res\configs\default.toml"
if (Test-Path (Join-Path $Root "skills")) {
  Copy-Item -Recurse -Force (Join-Path $Root "skills\*") "$Res\skills\"
}

$WebDist = Join-Path $Root "apps\web\dist"
if (-not (Test-Path (Join-Path $WebDist "index.html"))) {
  Write-Host "Building frontend (apps/web)…"
  Push-Location (Join-Path $Root "apps\web")
  if (-not (Test-Path "node_modules")) { npm ci }
  npm run build
  Pop-Location
}
if (-not (Test-Path (Join-Path $WebDist "index.html"))) {
  throw "Frontend dist missing at $WebDist — cannot package desktop app"
}
Copy-Item -Recurse -Force "$WebDist\*" "$Res\web\"

@"
MIT License — see repository root LICENSE if present.
OptionDesk AI is research software. No brokerage credentials are bundled.
"@ | Set-Content "$Res\LICENSE.txt"

@"
Third-party components include Tauri, Axum, Tokio, React, Lightweight Charts,
and optional Ollama. Yahoo Finance is an unofficial delayed data source.
Do not treat bundled attributions as live-trading certification.
"@ | Set-Content "$Res\THIRD_PARTY_NOTICES.txt"

Write-Host "Desktop resources synced -> $Res"
