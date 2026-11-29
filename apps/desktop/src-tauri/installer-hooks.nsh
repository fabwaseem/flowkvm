; FlowKVM NSIS hooks: Windows Defender Firewall rules.
; Every PC needs inbound TCP 47800 (when sharing its keyboard) and UDP 47801 (discovery beacons).
; Rules are scoped to the FlowKVM executable and to private/domain networks only.
; Adding rules needs elevation; on a per-user install without elevation this silently fails
; and Windows shows its normal firewall prompt on first use instead.

!macro NSIS_HOOK_POSTINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="FlowKVM"'
  nsExec::Exec 'netsh advfirewall firewall add rule name="FlowKVM" dir=in action=allow program="$INSTDIR\flowkvm-desktop.exe" protocol=TCP localport=47800 profile=private,domain'
  nsExec::Exec 'netsh advfirewall firewall add rule name="FlowKVM" dir=in action=allow program="$INSTDIR\flowkvm-desktop.exe" protocol=UDP localport=47801 profile=private,domain'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="FlowKVM"'
!macroend
