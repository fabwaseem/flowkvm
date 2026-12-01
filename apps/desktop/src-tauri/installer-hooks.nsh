; FlowKVM NSIS hooks.
;
; Firewall: every PC needs inbound TCP 47800 (when sharing its keyboard), UDP 47801 (discovery
; beacons), TCP 47802 (the "Add a PC" download page, only open while that dialog is) and TCP 47812
; (the phone remote, only open while it is on). Rules are
; scoped to the FlowKVM executable and to private/domain networks only. Adding rules needs
; elevation; on a per-user install without elevation this silently fails and Windows shows its
; normal firewall prompt on first use instead.
;
; Installer copy: the installer keeps a copy of itself next to the app, so "Add a PC" can hand it
; to another PC on the network without internet access. Updates refresh it.

!macro NSIS_HOOK_POSTINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="FlowKVM"'
  nsExec::Exec 'netsh advfirewall firewall add rule name="FlowKVM" dir=in action=allow program="$INSTDIR\flowkvm-desktop.exe" protocol=TCP localport=47800 profile=private,domain'
  nsExec::Exec 'netsh advfirewall firewall add rule name="FlowKVM" dir=in action=allow program="$INSTDIR\flowkvm-desktop.exe" protocol=UDP localport=47801 profile=private,domain'
  nsExec::Exec 'netsh advfirewall firewall add rule name="FlowKVM" dir=in action=allow program="$INSTDIR\flowkvm-desktop.exe" protocol=TCP localport=47802 profile=private,domain'
  nsExec::Exec 'netsh advfirewall firewall add rule name="FlowKVM" dir=in action=allow program="$INSTDIR\flowkvm-desktop.exe" protocol=TCP localport=47812 profile=private,domain'
  CopyFiles /SILENT "$EXEPATH" "$INSTDIR\FlowKVM-setup.exe"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Before the uninstaller removes the install folder, so the folder ends up empty.
  Delete "$INSTDIR\FlowKVM-setup.exe"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="FlowKVM"'
!macroend
