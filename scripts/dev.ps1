# Run the desktop app in development mode (Vite hot reload + debug engine) next to an
# installed FlowKVM: separate app id, data folder and ports, so the two never clash.
#   ./scripts/dev.ps1            # isolated (ports 47810/47811; won't see other PCs)
#   ./scripts/dev.ps1 -RealPorts # default ports: quit the installed FlowKVM first
param([switch]$RealPorts)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$env:FLOWKVM_HOME = Join-Path $env:APPDATA "FlowKVM-dev"
# Lets a second local instance (scripts/peer.ps1) see this one for testing the connect flow.
$env:FLOWKVM_SHARED_DISCOVERY = "1"
New-Item -ItemType Directory -Force $env:FLOWKVM_HOME | Out-Null
$cfg = Join-Path $env:FLOWKVM_HOME "config.toml"
if (-not (Test-Path $cfg) -and -not $RealPorts) {
  "[network]`nport = 47810`ndiscovery_port = 47811`n" | Set-Content -Encoding utf8NoBOM $cfg
}
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location (Join-Path $root "apps/desktop")
npm run tauri -- dev --config src-tauri/tauri.dev.conf.json
