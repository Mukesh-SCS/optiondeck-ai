# Invoked by Tauri beforeBuildCommand — resolves paths from repo root.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if ($env:TAURI_SKIP_BEFORE_BUILD -eq "1") {
  Write-Host "TAURI_SKIP_BEFORE_BUILD=1 — verifying existing frontend dist + resources"
  $distIndex = Join-Path $Root "apps\web\dist\index.html"
  if (-not (Test-Path $distIndex)) { throw "apps/web/dist missing — cannot skip beforeBuild" }
  $assets = Get-ChildItem (Join-Path $Root "apps\web\dist") -Recurse -Include *.js,*.mjs,*.css
  if ($assets.Count -lt 2) { throw "frontend dist incomplete" }
  & (Join-Path $PSScriptRoot "sync-desktop-resources.ps1")
  exit 0
}

$Web = Join-Path $Root "apps\web"
if (-not (Test-Path (Join-Path $Web "package-lock.json"))) {
  throw "Missing apps/web/package-lock.json — run npm install in apps/web"
}
Push-Location $Web
npm ci
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
npm run build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Pop-Location

$assets = Get-ChildItem (Join-Path $Web "dist") -Recurse -Include *.js,*.mjs,*.css
if ($assets.Count -lt 2) { throw "frontend bundle incomplete after build" }

& (Join-Path $PSScriptRoot "sync-desktop-resources.ps1")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
