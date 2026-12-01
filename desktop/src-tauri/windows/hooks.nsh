; kitedrop installer hooks (design §8, D47): per-user install, Private-profile firewall rule, classic "Send to"
; entry. The installer runs without administrator rights; it asks for them once, only to add the firewall rule
; when that rule is missing.

!define KD_FW_RULE "kitedrop LAN"

!macro NSIS_HOOK_PREINSTALL
  ; Stop every running kitedrop of this user (no administrator rights needed), so the update needs no
  ; question. A copy running from another folder (a per-machine install in Program Files, before D47)
  ; would otherwise keep the single-instance lock, and the new copy started at the end would hand over
  ; to it and exit (seen 2026-11-30). By image name, not by path: the installer is 32-bit, and a 32-bit
  ; process cannot read a 64-bit process's path through Get-Process; paths can also differ only in
  ; 8.3 short names. Another user's kitedrop is refused (access denied) and keeps running.
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM kitedrop.exe'
  Pop $0
  Sleep 500
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Inbound rule for kitedrop's ports (TCP 52525-52534, mDNS UDP 5353), Private profile only. It is bound to
  ; the ports, not to the program path, so a new install folder keeps it and updates need no administrator
  ; rights. Reading rules needs none either (exit code 1 = no rule with that name). If the user declines the
  ; prompt, the install still completes: sending works, receiving on this PC does not.
  nsExec::Exec 'netsh advfirewall firewall show rule name="${KD_FW_RULE}"'
  Pop $0
  ${If} $0 != 0
  ${AndIfNot} ${Silent}
    ; The old rule "kitedrop" was bound to C:\Program Files\kitedrop\kitedrop.exe (before D47).
    ExecShellWait "runas" "$SYSDIR\cmd.exe" '/c netsh advfirewall firewall delete rule name="kitedrop" & netsh advfirewall firewall delete rule name="${KD_FW_RULE}" & netsh advfirewall firewall add rule name="${KD_FW_RULE}" dir=in action=allow protocol=TCP localport=52525-52534 profile=private enable=yes & netsh advfirewall firewall add rule name="${KD_FW_RULE}" dir=in action=allow protocol=UDP localport=5353 profile=private enable=yes' SW_HIDE
  ${EndIf}
  ; "Send to" menu entry for this user.
  CreateShortCut "$SENDTO\kitedrop.lnk" "$INSTDIR\kitedrop.exe" "--send"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The firewall rule stays: removing it needs administrator rights (docs/release.md says how).
  Delete "$SENDTO\kitedrop.lnk"
!macroend
