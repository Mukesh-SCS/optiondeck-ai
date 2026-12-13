# Start OptionDesk AI for Monday market testing (browser workflow).
# Usage: .\scripts\start-market-test.ps1
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "=== OptionDesk AI — market test startup ==="
& "$PSScriptRoot\preflight.ps1"

Write-Host "==> Building frontend"
Push-Location "apps\web"
if (-not (Test-Path "node_modules")) { npm ci }
npm run build
Pop-Location

Write-Host "==> Building and starting Rust server (localhost only)"
$env:OPTIONDESK_BIND = "127.0.0.1:8080"
$env:OPTIONDESK_DATA_DIR = Join-Path $Root "data"
$env:OPTIONDESK_SKILLS_DIR = Join-Path $Root "skills"
$env:OPTIONDESK_STATIC_DIR = Join-Path $Root "apps\web\dist"
$env:OPTIONDESK_CONFIG = Join-Path $Root "configs\default.toml"

# Do not enable simulated market mode by default
Remove-Item Env:MARKET_DATA_MODE -ErrorAction SilentlyContinue

Start-Process -FilePath "cargo" -ArgumentList @("run","-p","optiondesk-server","--release","--bin","optiondesk-ai") -NoNewWindow

Write-Host "==> Waiting for health"
$ok = $false
for ($i = 1; $i -le 60; $i++) {
  try {
    $r = Invoke-WebRequest -Uri "http://127.0.0.1:8080/api/health" -UseBasicParsing -TimeoutSec 2
    if ($r.StatusCode -eq 200) { $ok = $true; break }
  } catch { Start-Sleep -Seconds 1 }
}
if (-not $ok) { throw "Server health check failed on http://127.0.0.1:8080/api/health" }

Write-Host "Health OK. Opening trading terminal…"
Start-Process "http://127.0.0.1:8080/"
Write-Host "Backend bound to localhost only. Ollama optional at http://127.0.0.1:11434"
