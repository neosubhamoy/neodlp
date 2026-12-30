!macro NSIS_HOOK_POSTINSTALL
  ; Up to 0.4.5 it was a program. The uninstaller no longer knows it
  Delete "$INSTDIR\neodlp-pot.exe"
  ; Add Registry Keys for Chrome Native Messaging Host
  WriteRegStr HKCU "Software\Google\Chrome\NativeMessagingHosts\com.neosubhamoy.neodlp" "" "$INSTDIR\chrome.json"
  ; Add Registry Keys for Firefox Native Messaging Host
  WriteRegStr HKCU "Software\Mozilla\NativeMessagingHosts\com.neosubhamoy.neodlp" "" "$INSTDIR\firefox.json"
  ; Add entry for automatic startup with Windows
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" "$\"$INSTDIR\neodlp.exe$\" --hidden --autostart"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove the Registry entries
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.neosubhamoy.neodlp"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.neosubhamoy.neodlp"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}"
!macroend
