# Measure Fast / Specialist / Deep latency against a running local backend.
# Does not print tokens. Requires OPTIONDESK session token and backend on :8080.
param(
  [string]$BaseUrl = "http://127.0.0.1:8080",
  [int]$ConcurrencyHint = 1
)

$ErrorActionPreference = "Stop"
$tokenPath = Join-Path (Split-Path $PSScriptRoot -Parent) "data\.session_token"
if (-not (Test-Path $tokenPath)) { throw "Missing data/.session_token — start the backend first." }
$token = (Get-Content $tokenPath -Raw).Trim()
$headers = @{ Authorization = "Bearer $token"; "Content-Type" = "application/json" }

Write-Host "AI latency probe (concurrency setting is server-side; hint=$ConcurrencyHint)"
Write-Host "Modes: offline, fast, specialist, deep — cold-ish sequential runs"

function Invoke-Analyze([string]$mode) {
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  try {
    $r = Invoke-RestMethod -Uri "$BaseUrl/api/ai/analyze?mode=$mode" -Headers $headers -Method POST -TimeoutSec 180
    $sw.Stop()
    $agents = @()
    if ($r.agents) { $agents = $r.agents }
    $statuses = ($agents | ForEach-Object { "$($_.agent)=$($_.status)" }) -join "; "
    [pscustomobject]@{
      mode = $mode
      ok = [bool]$r.ok
      provider = $r.provider
      model = $r.model
      latency_ms_server = $r.latency_ms
      latency_ms_wall = $sw.ElapsedMilliseconds
      run_id = $r.run_id
      error = $r.error
      agents = $statuses
    }
  } catch {
    $sw.Stop()
    [pscustomobject]@{
      mode = $mode
      ok = $false
      provider = ""
      model = ""
      latency_ms_server = $null
      latency_ms_wall = $sw.ElapsedMilliseconds
      run_id = $null
      error = $_.Exception.Message
      agents = ""
    }
  }
}

$results = @()
foreach ($m in @("offline", "fast", "specialist", "deep")) {
  Write-Host "Running $m ..."
  $results += Invoke-Analyze $m
}

$results | Format-Table -AutoSize
$results | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $env:TEMP "optiondesk-ai-latency.json")
Write-Host "Wrote $($env:TEMP)\optiondesk-ai-latency.json"
Write-Host "Note: Gemini cloud calls require cloud_opt_in. Offline must show provider=offline with zero cloud traffic."
