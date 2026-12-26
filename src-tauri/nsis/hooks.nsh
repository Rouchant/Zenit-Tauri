!include "nsDialogs.nsh"
!include "LogicLib.nsh"

; El desinstalador ahora es estándar y no requiere contraseña.
!macro NSIS_HOOK_PREUNINSTALL
    ; Sin restricciones.
!macroend

!macro NSIS_HOOK_POSTINSTALL
    ; 1. Paso SÍNCRONO y rápido (con privilegios de Administrador del instalador):
    ;    Desbloquear Zone.Identifier (SmartScreen) y registrar exclusiones de Defender ANTES de que Zenit arranque.
    nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\Install-Kiosk.ps1" -InstallDir "$INSTDIR" -UnblockOnly'
    Pop $0

    ; 2. Paso en segundo plano: ajustes de energía (powercfg) y hardening de registro sin bloquear el cierre del instalador.
    Exec 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\Install-Kiosk.ps1" -InstallDir "$INSTDIR"'
!macroend
