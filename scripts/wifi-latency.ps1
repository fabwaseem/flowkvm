# Measure Wi-Fi latency to the router over the Wi-Fi adapter (works even when Ethernet is
# also connected) and print percentiles. Usage: ./scripts/wifi-latency.ps1 -Count 60
param([int]$Count = 60, [string]$Alias = "Wi-Fi", [int]$IntervalMs = 250)
$c = Get-NetIPConfiguration -InterfaceAlias $Alias
$ip = $c.IPv4Address.IPAddress
$gw = $c.IPv4DefaultGateway.NextHop
$times = @()
for ($i = 0; $i -lt $Count; $i++) {
  $line = (ping -n 1 -w 1000 -S $ip $gw | Select-String "time[=<](\d+)ms")
  if ($line) { $times += [int]$line.Matches[0].Groups[1].Value } else { $times += 1000 }
  Start-Sleep -Milliseconds $IntervalMs
}
$s = $times | Sort-Object
function P($q) { $s[[math]::Min($s.Count - 1, [math]::Ceiling($s.Count * $q) - 1)] }
"{0} pings via {1} -> {2}: p50 {3} ms, p95 {4} ms, p99 {5} ms, max {6} ms, lost {7}" -f `
  $Count, $ip, $gw, (P 0.5), (P 0.95), (P 0.99), $s[-1], ($times | Where-Object { $_ -ge 1000 }).Count
