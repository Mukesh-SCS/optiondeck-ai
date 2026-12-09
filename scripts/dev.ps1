# OptionDesk AI local dev helpers (PowerShell)
# Usage:
#   .\scripts\dev.ps1 server
#   .\scripts\dev.ps1 web
#   .\scripts\dev.ps1 test

param(
    [Parameter(Position = 0)]
    [ValidateSet("server", "web", "test", "build-web")]
    [string]$Cmd = "server"
)

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

switch ($Cmd) {
    "server" {
        cargo run -p optiondesk-server
    }
    "web" {
        Set-Location "$Root\apps\web"
        if (-not (Test-Path node_modules)) { npm install }
        npm run dev
    }
    "build-web" {
        Set-Location "$Root\apps\web"
        npm install
        npm run build
    }
    "test" {
        cargo test --workspace
        Set-Location "$Root\apps\web"
        npm run typecheck
        npm run build
    }
}
