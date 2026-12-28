; Hooks of the NSIS installer Tauri builds (tauri.conf.json > bundle > windows > nsis >
; installerHooks).

; Before the files go: the Explorer thumbnail provider (registered by "Set as default"
; with regsvr32) is unregistered, so Explorer does not keep loading a DLL that is no
; longer there. Unregistering also removes the file associations "Set as default" wrote
; (the 3Dv.Viewer.<ext> ProgIDs, the extensions that still point at them and their
; thumbnail handler keys, see thumbnail-provider/src/register.rs). Not on an update: the
; new version installs to the same place and keeps the registration.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ${If} ${FileExists} "$INSTDIR\thumbnail-dll\3DvThumb.dll"
      nsExec::Exec '"$SYSDIR\regsvr32.exe" /u /s "$INSTDIR\thumbnail-dll\3DvThumb.dll"'
    ${EndIf}
  ${EndIf}
!macroend

; "Delete the application data" also clears Explorer's thumbnail and icon caches, which
; still hold the pictures 3Dv drew of the user's models (same as iconcache.bat). Explorer
; holds the cache files open, so it is restarted around the deletion.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    nsExec::Exec '"$SYSDIR\taskkill.exe" /f /im explorer.exe'
    Sleep 1500
    Delete "$LOCALAPPDATA\Microsoft\Windows\Explorer\thumbcache_*.db"
    Delete "$LOCALAPPDATA\Microsoft\Windows\Explorer\iconcache_*.db"
    Delete "$LOCALAPPDATA\IconCache.db"
    Exec '"$WINDIR\explorer.exe"'
  ${EndIf}
!macroend
