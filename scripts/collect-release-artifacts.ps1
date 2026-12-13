param(
  [Parameter(Mandatory = $true)][string]$Version,
  [string]$GitSha = "unknown"
)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

# Prefer fresh build outputs only — refuse missing installer
$search = @()
if ($env:CARGO_TARGET_DIR) {
  $search += (Join-Path $env:CARGO_TARGET_DIR "release\bundle\nsis")
}
$search += @(
  (Join-Path $Root "apps\desktop\src-tauri\target\release\bundle\nsis"),
  (Join-Path $Root "target\release\bundle\nsis")
)

$bundle = $null
$newest = Get-Date 0
foreach ($dir in $search) {
  if (-not (Test-Path $dir)) { continue }
  Get-ChildItem $dir -Filter "*.exe" -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.LastWriteTime -gt $newest) {
      $newest = $_.LastWriteTime
      $bundle = $_
    }
  }
}
if (-not $bundle) { throw "NSIS installer not found — refusing to publish stale/missing artifacts" }

# Freshness: must be newer than 2 hours (same CI job)
$ageMin = ((Get-Date) - $bundle.LastWriteTime).TotalMinutes
if ($ageMin -gt 120) {
  throw "Installer looks stale (age ${ageMin}m) — refusing to publish"
}

$dest = Join-Path $Root "dist-release"
if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
New-Item -ItemType Directory -Force -Path $dest | Out-Null

$outName = "OptionDesk-AI_${Version}_x64-setup.exe"
Copy-Item $bundle.FullName (Join-Path $dest $outName) -Force
$hash = (Get-FileHash -Algorithm SHA256 (Join-Path $dest $outName)).Hash.ToLower()
@"
OptionDesk AI Windows x64 NSIS
$hash  $outName
"@ | Set-Content (Join-Path $dest "SHA256SUMS.txt")

(Join-Path $dest $outName) | Set-Content (Join-Path $dest "INSTALLER_PATH.txt")

@"
# OptionDesk AI v$Version

Prerelease Windows installer for local SPY options research and paper trading.

## Assets
- $outName
- SHA256SUMS.txt

## Checksum
SHA256 $hash

## Notes
- Yahoo Finance data is delayed/unofficial — never treated as verified LIVE.
- Live brokerage execution is disabled.
- Ollama (qwen3:4b-instruct) is optional for AI explanations.
- Unsigned installer for personal beta — Windows SmartScreen may warn; do not disable Defender.
- This is not production-ready for real-money trading.

## Install
1. Download the Setup.exe and verify SHA-256.
2. Run the per-user NSIS installer.
3. Launch OptionDesk AI from the Start menu.
4. Optionally start Ollama with model qwen3:4b-instruct.

Git SHA: $GitSha
"@ | Set-Content (Join-Path $dest "RELEASE_NOTES.md")

Write-Host "Collected $outName sha256=$hash"
if ($env:GITHUB_OUTPUT) {
  "installer=dist-release/$outName" | Out-File -FilePath $env:GITHUB_OUTPUT -Append -Encoding utf8
  "installer_name=$outName" | Out-File -FilePath $env:GITHUB_OUTPUT -Append -Encoding utf8
  "sha256=$hash" | Out-File -FilePath $env:GITHUB_OUTPUT -Append -Encoding utf8
}
