; kitedrop installer hooks (design §8, D47): per-user install, Private-profile firewall rule, classic "Send to"
; entry. The installer runs without administrator rights; it asks for them once, only to add the firewall rule
; when that rule is missing.

!define KD_FW_RULE "kitedrop LAN"

!macro NSIS_HOOK_PREINSTALL
  ; A kitedrop running from another folder (a per-machine install in Program Files, before D47) holds the
  ; single-instance lock: the new copy started at the end would hand over to it and exit. It belongs to this
  ; user, so stopping it needs no administrator rights. The copy in $INSTDIR is left to Tauri's own check.
  nsExec::Exec `powershell -NoProfile -NonInteractive -Command "$$p = Get-Process kitedrop -ErrorAction SilentlyContinue | Where-Object { $$_.Path -and $$_.Path -ne '$INSTDIR\kitedrop.exe' }; $$p | Stop-Process -Force -ErrorAction SilentlyContinue; $$p | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue"`
  Pop $0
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
