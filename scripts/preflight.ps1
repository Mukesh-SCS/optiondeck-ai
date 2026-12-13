# Reproducible readiness checks for Monday market testing (browser or desktop).
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$failed = @()

function Check([string]$Name, [scriptblock]$Block) {
  Write-Host -NoNewline "check $Name … "
  try {
    & $Block
    Write-Host "OK"
  } catch {
    Write-Host "FAIL"
    Write-Host "  $_"
    $script:failed += $Name
  }
}

Check "rustc" { rustc --version | Out-Null }
Check "cargo" { cargo --version | Out-Null }
Check "node" { node --version | Out-Null }
Check "npm" { npm --version | Out-Null }
Check "config" {
  if (-not (Test-Path "configs\default.toml")) { throw "missing configs/default.toml" }
}
Check "skills" {
  if (-not (Test-Path "skills")) { throw "missing skills/" }
}
Check "ollama" {
  try {
    $r = Invoke-WebRequest -Uri "http://127.0.0.1:11434/api/tags" -UseBasicParsing -TimeoutSec 3
    if ($r.StatusCode -ne 200) { throw "status $($r.StatusCode)" }
    $body = $r.Content | ConvertFrom-Json
    $names = @($body.models | ForEach-Object { $_.name })
    if ($names -notcontains "qwen3:4b-instruct" -and -not ($names | Where-Object { $_ -like "qwen3:4b-instruct*" })) {
      Write-Host "  warn: qwen3:4b-instruct not listed (AI optional)"
    }
  } catch {
    Write-Host "  warn: Ollama not reachable (optional)"
  }
}
Check "no-required-api-keys" {
  $cfg = Get-Content "configs\default.toml" -Raw
  if ($cfg -match "api_key\s*=") { throw "config appears to require API keys" }
}

if ($failed.Count -gt 0) {
  Write-Host ""
  Write-Host "Preflight FAILED: $($failed -join ', ')"
  exit 1
}
Write-Host ""
Write-Host "Preflight passed. Optional Ollama warnings do not block startup."
