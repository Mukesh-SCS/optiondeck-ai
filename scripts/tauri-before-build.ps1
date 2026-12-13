# Invoked by Tauri beforeBuildCommand — resolves paths from repo root.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Web = Join-Path $Root "apps\web"
if (-not (Test-Path (Join-Path $Web "package-lock.json"))) {
  throw "Missing apps/web/package-lock.json — run npm install in apps/web"
}
Push-Location $Web
npm ci
npm run build
Pop-Location
& (Join-Path $PSScriptRoot "sync-desktop-resources.ps1")
