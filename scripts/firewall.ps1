# Add (or remove with -Remove) Windows Defender Firewall rules for FlowKVM when it was not
# installed with the NSIS installer. Run in an elevated PowerShell.
#   ./scripts/firewall.ps1 -Exe "C:\path\to\flowkvm-desktop.exe"
param([string]$Exe = "$env:LOCALAPPDATA\FlowKVM\flowkvm-desktop.exe", [switch]$Remove)

Get-NetFirewallRule -DisplayName "FlowKVM*" -ErrorAction SilentlyContinue | Remove-NetFirewallRule
if ($Remove) { "FlowKVM firewall rules removed"; return }

# Host: inbound TCP for client connections. Client: inbound UDP for discovery beacons.
New-NetFirewallRule -DisplayName "FlowKVM (TCP 47800)" -Direction Inbound -Action Allow `
  -Program $Exe -Protocol TCP -LocalPort 47800 -Profile Private,Domain | Out-Null
New-NetFirewallRule -DisplayName "FlowKVM discovery (UDP 47801)" -Direction Inbound -Action Allow `
  -Program $Exe -Protocol UDP -LocalPort 47801 -Profile Private,Domain | Out-Null
"FlowKVM firewall rules added for $Exe (private/domain networks)"
