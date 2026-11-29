# Run a second, headless FlowKVM next to ./scripts/dev.ps1 to try the connect flow on one PC.
# It appears in the dev app as "TEST-PEER". Type commands into this window:
#   nearby | connect WASI-PC share | connect WASI-PC receive | accept WASI-PC CODE | decline NAME | quit
# Its keyboard/mouse sharing is off, so it never takes over your real input.
param([string]$Name = "TEST-PEER")
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$env:FLOWKVM_HOME = Join-Path $env:APPDATA "FlowKVM-peer"
$env:FLOWKVM_SHARED_DISCOVERY = "1"
New-Item -ItemType Directory -Force $env:FLOWKVM_HOME | Out-Null
"machine_name = `"$Name`"`n[network]`nport = 47812`ndiscovery_port = 47811`n[input]`nsharing_enabled = false`n" |
  Set-Content -Encoding utf8NoBOM (Join-Path $env:FLOWKVM_HOME "config.toml")
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location $root
cargo run -q -p flowkvm-headless -- --interval 3600
