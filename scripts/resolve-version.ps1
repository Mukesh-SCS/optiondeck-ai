# Validate version consistency and emit GITHUB_OUTPUT fields.
# Sources of truth must match (tag optional on workflow_dispatch).
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

function Read-CargoWorkspaceVersion {
  $toml = Get-Content (Join-Path $Root "Cargo.toml") -Raw
  if ($toml -match '(?m)^version\s*=\s*"([^"]+)"') { return $Matches[1] }
  throw "workspace version not found in Cargo.toml"
}

$cargo = Read-CargoWorkspaceVersion
$web = (Get-Content (Join-Path $Root "apps\web\package.json") -Raw | ConvertFrom-Json).version
$desk = (Get-Content (Join-Path $Root "apps\desktop\package.json") -Raw | ConvertFrom-Json).version
$tauriJson = Get-Content (Join-Path $Root "apps\desktop\src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
$tauri = $tauriJson.version

$versions = @($cargo, $web, $desk, $tauri) | Select-Object -Unique
if ($versions.Count -ne 1) {
  throw "Version mismatch: cargo=$cargo web=$web desktop=$desk tauri=$tauri"
}

if ($env:GITHUB_REF_TYPE -eq "tag") {
  $tagVer = $env:GITHUB_REF_NAME.TrimStart("v")
  if ($tagVer -ne $cargo) {
    throw "Git tag version '$tagVer' does not match project version '$cargo'"
  }
}

# Keep full SHA-256 identity (64 hex chars). Short form is display-only.
$fullSha = if ($env:GITHUB_SHA) { $env:GITHUB_SHA.Trim() } else { "local" }
$shortSha = if ($fullSha.Length -ge 12) { $fullSha.Substring(0, 12) } else { $fullSha }
Write-Host "Validated version=$cargo git_sha_full=$fullSha git_sha_short=$shortSha"

if ($env:GITHUB_OUTPUT) {
  "version=$cargo" | Out-File -FilePath $env:GITHUB_OUTPUT -Append -Encoding utf8
  "git_sha=$shortSha" | Out-File -FilePath $env:GITHUB_OUTPUT -Append -Encoding utf8
  "git_sha_full=$fullSha" | Out-File -FilePath $env:GITHUB_OUTPUT -Append -Encoding utf8
}
