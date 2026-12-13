# Verify a packaged NSIS installer and basic expected layout.
# Usage:
#   .\scripts\verify-desktop-release.ps1 [-InstallerPath path\to\setup.exe]
param(
  [string]$InstallerPath = ""
)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if (-not $InstallerPath) {
  $dirs = @(
    "apps\desktop\src-tauri\target\release\bundle\nsis",
    "target\release\bundle\nsis",
    "dist-release"
  )
  foreach ($d in $dirs) {
    $p = Join-Path $Root $d
    if (Test-Path $p) {
      $found = Get-ChildItem $p -Filter "*.exe" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
      if ($found) { $InstallerPath = $found.FullName; break }
    }
  }
}

if (-not $InstallerPath -or -not (Test-Path $InstallerPath)) {
  throw "Installer not found. Build with .\scripts\build-desktop.ps1 first."
}

$hash = (Get-FileHash -Algorithm SHA256 $InstallerPath).Hash.ToLower()
$sizeMB = [math]::Round((Get-Item $InstallerPath).Length / 1MB, 2)

Write-Host "Installer : $InstallerPath"
Write-Host "Size      : $sizeMB MB"
Write-Host "SHA256    : $hash"
Write-Host "Version   : 0.2.0-beta.1 (expected product version)"

$required = @(
  "apps\desktop\src-tauri\resources\configs\default.toml",
  "apps\desktop\src-tauri\resources\LICENSE.txt",
  "apps\desktop\src-tauri\tauri.conf.json"
)
foreach ($r in $required) {
  $full = Join-Path $Root $r
  if (-not (Test-Path $full)) { throw "Missing required file: $r" }
  Write-Host "OK resource: $r"
}

Write-Host ""
Write-Host "Automated checks passed for installer artifact presence and resources."
Write-Host "Manual on this PC after install:"
Write-Host "  - App starts without Rust/Node/VS Code installed"
Write-Host "  - Backend health OK; clean shutdown leaves no orphan process"
Write-Host "  - Works with Ollama up and with Ollama down"
Write-Host "  - Data persists under %APPDATA%\\ai.optiondesk.desktop"
