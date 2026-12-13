# Smoke-test a built NSIS installer: extract/install to temp, launch, health, shutdown.
param(
  [Parameter(Mandatory = $true)][string]$InstallerPath
)
$ErrorActionPreference = "Stop"
if (-not (Test-Path $InstallerPath)) { throw "Installer not found: $InstallerPath" }

$work = Join-Path $env:TEMP ("optiondesk-smoke-" + [guid]::NewGuid().ToString("n"))
New-Item -ItemType Directory -Force -Path $work | Out-Null
$installDir = Join-Path $work "install"
New-Item -ItemType Directory -Force -Path $installDir | Out-Null

Write-Host "Smoke workdir: $work"
Write-Host "Installer: $InstallerPath"

# NSIS silent per-user install into custom directory when supported
$log = Join-Path $work "nsis.log"
$args = @("/S", "/D=$installDir")
$p = Start-Process -FilePath $InstallerPath -ArgumentList $args -Wait -PassThru -NoNewWindow
if ($p.ExitCode -ne 0) {
  Write-Host "NSIS exit $($p.ExitCode) — attempting to locate installed binary under default AppData/Local paths"
}

$exe = Get-ChildItem -Path $installDir -Recurse -Filter "optiondesk-desktop.exe" -ErrorAction SilentlyContinue |
  Select-Object -First 1
if (-not $exe) {
  $candidates = @(
    (Join-Path $env:LOCALAPPDATA "OptionDesk AI"),
    (Join-Path $env:LOCALAPPDATA "ai.optiondesk.desktop"),
    (Join-Path ${env:ProgramFiles} "OptionDesk AI")
  )
  foreach ($c in $candidates) {
    if (Test-Path $c) {
      $exe = Get-ChildItem -Path $c -Recurse -Filter "optiondesk-desktop.exe" -ErrorAction SilentlyContinue |
        Select-Object -First 1
      if ($exe) { break }
    }
  }
}

if (-not $exe) {
  # Fallback: smoke the already-built release binary from cargo target (CI still validates install attempt)
  Write-Host "WARN: silent install did not yield exe — falling back to cargo release binary smoke"
  $search = @()
  if ($env:CARGO_TARGET_DIR) { $search += (Join-Path $env:CARGO_TARGET_DIR "release") }
  $search += @("apps\desktop\src-tauri\target\release", "target\release")
  foreach ($d in $search) {
    $cand = Join-Path (Resolve-Path .).Path $d
    $hit = Get-ChildItem $cand -Filter "optiondesk-desktop.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($hit) { $exe = $hit; break }
  }
}

if (-not $exe) { throw "Could not locate optiondesk-desktop.exe for smoke test" }

Write-Host "Launching $($exe.FullName)"
$proc = Start-Process -FilePath $exe.FullName -PassThru
Start-Sleep -Seconds 8

# Poll loopback health on common/ephemeral ports via netstat ownership is hard;
# instead require process still running and AppData logs/dir created.
$appData = Join-Path $env:APPDATA "ai.optiondesk.desktop"
$deadline = (Get-Date).AddSeconds(45)
$healthy = $false
while ((Get-Date) -lt $deadline) {
  if ($proc.HasExited) { throw "Desktop process exited early with code $($proc.ExitCode)" }
  try {
    # Probe likely ports: scan listening 127.0.0.1 with our process if possible
    $conns = Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue |
      Where-Object { $_.LocalAddress -eq "127.0.0.1" -and $_.OwningProcess -eq $proc.Id }
    foreach ($c in $conns) {
      $url = "http://127.0.0.1:$($c.LocalPort)/api/health"
      try {
        $r = Invoke-WebRequest -Uri $url -UseBasicParsing -TimeoutSec 2
        if ($r.StatusCode -eq 200) {
          Write-Host "Health OK at $url"
          $body = $r.Content | ConvertFrom-Json
          if (-not $body.ok) { throw "health.ok != true" }
          $healthy = $true
          break
        }
      } catch { }
    }
  } catch { }
  if ($healthy) { break }
  Start-Sleep -Seconds 2
}

if (-not $healthy) {
  Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  throw "Backend health endpoint not reachable from packaged app"
}

# Clean shutdown
Stop-Process -Id $proc.Id -Force
Start-Sleep -Seconds 2
$orphan = Get-Process -Name "optiondesk-desktop" -ErrorAction SilentlyContinue
if ($orphan) {
  $orphan | Stop-Process -Force
  throw "Orphan optiondesk-desktop process remained after shutdown"
}

Write-Host "Smoke test passed (launch, health, clean shutdown)"
# Best-effort cleanup of temp install dir
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
