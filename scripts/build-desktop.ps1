# Build the Windows NSIS installer for OptionDesk AI.
# Usage (from repo root):
#   .\scripts\build-desktop.ps1
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "==> Validating Rust"
rustc --version
cargo --version

Write-Host "==> Validating Node.js"
node --version
npm --version

Write-Host "==> Syncing desktop resources (frontend + skills + config)"
& "$PSScriptRoot\sync-desktop-resources.ps1"

Write-Host "==> Installing desktop Tauri CLI deps"
Push-Location (Join-Path $Root "apps\desktop")
if (-not (Test-Path "node_modules")) { npm ci }
if (-not (Test-Path "package-lock.json")) { npm install }

$env:OPTIONDESK_GIT_SHA = (git rev-parse --short HEAD 2>$null)
if (-not $env:OPTIONDESK_GIT_SHA) { $env:OPTIONDESK_GIT_SHA = "unknown" }

Write-Host "==> Building Tauri NSIS bundle"
npm run build:nsis
Pop-Location

$candidates = @(
  (Join-Path $Root "apps\desktop\src-tauri\target\release\bundle\nsis"),
  (Join-Path $Root "target\release\bundle\nsis")
)
if ($env:CARGO_TARGET_DIR) {
  $candidates = @((Join-Path $env:CARGO_TARGET_DIR "release\bundle\nsis")) + $candidates
}
$installer = $null
foreach ($dir in $candidates) {
  if (Test-Path $dir) {
    $installer = Get-ChildItem $dir -Filter "*.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($installer) { break }
  }
}
if (-not $installer) {
  throw "NSIS installer was not produced. Check Tauri build logs."
}

$dist = Join-Path $Root "dist-release"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item $installer.FullName (Join-Path $dist $installer.Name) -Force
$hash = (Get-FileHash -Algorithm SHA256 $installer.FullName).Hash.ToLower()
"$hash  $($installer.Name)" | Set-Content (Join-Path $dist "SHA256SUMS.txt")

Write-Host ""
Write-Host "Installer: $($installer.FullName)"
Write-Host "Copied to: $(Join-Path $dist $installer.Name)"
Write-Host "SHA256: $hash"
Write-Host "Done."
