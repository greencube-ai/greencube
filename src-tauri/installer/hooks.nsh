; GreenCube NSIS installer hooks (bundle.windows.nsis.installerHooks).
;
; PREINSTALL: the stock CheckIfAppIsRunning prompt-and-kill can lose a race —
; the tray-resident instance, its in-app auto-updater, or a vision sidecar
; worker can still be holding app.exe when file copy starts, which surfaces
; as "Error opening file for writing: app.exe" (seen on a real 0.1.5 manual
; install over a running app). Quietly kill any instance owned by this user
; BEFORE the stock check runs, then wait until app.exe is actually writable
; instead of hoping a fixed 500ms was enough.
!macro NSIS_HOOK_PREINSTALL
  nsis_tauri_utils::FindProcessCurrentUser "app.exe"
  Pop $R0
  ${If} $R0 = 0
    nsis_tauri_utils::KillProcessCurrentUser "app.exe"
    Pop $R0
    Sleep 800
  ${EndIf}

  ; Wait (up to ~6s) for Windows to release the executable's file lock.
  IfFileExists "$INSTDIR\app.exe" 0 preinstall_lock_done
  StrCpy $R1 0
  preinstall_lock_retry:
    ClearErrors
    FileOpen $R2 "$INSTDIR\app.exe" a
    IfErrors 0 preinstall_lock_open_ok
      IntOp $R1 $R1 + 1
      ${If} $R1 < 12
        Sleep 500
        Goto preinstall_lock_retry
      ${EndIf}
      ; Still locked after ~6s — fall through and let the stock error/retry
      ; dialog handle it rather than aborting silently.
      Goto preinstall_lock_done
    preinstall_lock_open_ok:
      FileClose $R2
  preinstall_lock_done:
!macroend
