!include "MUI2.nsh"
!include "FileFunc.nsh"

Name "SIGINAK PORTAL v2.0.0"
OutFile "/out/SIGINAK_PORTAL-2.0.0-win64-setup.exe"
InstallDir "$PROGRAMFILES64\SIGINAK PORTAL"
InstallDirRegKey HKLM "Software\SIGINAK PORTAL" "InstallDir"
RequestExecutionLevel admin
Target amd64-unicode
Unicode True

!define MUI_ICON "/work/packaging/assets/siginak-portal.ico"
!define MUI_UNICON "/work/packaging/assets/siginak-portal.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\SIGINAK_WINDOWS.exe"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "English"

Section "SIGINAK PORTAL (Ana Uygulama + Acil Harita)" SecMain
  SectionIn RO
  SetShellVarContext all

  ; Gracefully close any already-running instances before overwriting executables
  nsExec::ExecToLog 'taskkill /F /IM SIGINAK_WINDOWS.exe /T'
  nsExec::ExecToLog 'taskkill /F /IM ACIL_HARITA_WINDOWS.exe /T'

  ; Check Microsoft Edge WebView2 Runtime availability (portal automatically falls back to browser if absent)
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  StrCmp $0 "" 0 wv2_ok
  ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  StrCmp $0 "" 0 wv2_ok
    DetailPrint "WebView2 Runtime bulunamadi - uygulama varsayilan tarayicida acilacak (headless fallback)."
    IfSilent wv2_ok
    MessageBox MB_ICONINFORMATION|MB_OK "Bilgi: Microsoft Edge WebView2 Runtime tespit edilemedi.$\r$\nSIGINAK PORTAL kurulumu tamamlanacak ve acilista otomatik olarak varsayilan tarayicinizda (Edge/Firefox/Chrome) acilacaktir."
  wv2_ok:

  SetOutPath "$INSTDIR"
  File "/out/SIGINAK_WINDOWS.exe"
  File "/out/ACIL_HARITA_WINDOWS.exe"
  File "/work/packaging/assets/siginak-portal.ico"
  File "/work/packaging/assets/KURULUM_OKU.txt"

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0

  WriteRegStr HKLM "Software\SIGINAK PORTAL" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "DisplayName" "SIGINAK PORTAL (Cevrimdisi Bilgi, Harita & Yapay Zeka)"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "DisplayIcon" "$INSTDIR\siginak-portal.ico"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "DisplayVersion" "2.0.0"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "Publisher" "SIGINAK PORTAL"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "URLInfoAbout" "https://github.com/AllLiveSupport/offline-shelter-portal"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "EstimatedSize" "$0"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL" "NoRepair" 1
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\SIGINAK PORTAL"
  CreateShortcut "$SMPROGRAMS\SIGINAK PORTAL\SIGINAK PORTAL.lnk" "$INSTDIR\SIGINAK_WINDOWS.exe" "" "$INSTDIR\siginak-portal.ico"
  CreateShortcut "$SMPROGRAMS\SIGINAK PORTAL\SIGINAK PORTAL (Web Tarayici Modu).lnk" "$INSTDIR\SIGINAK_WINDOWS.exe" "--web" "$INSTDIR\siginak-portal.ico"
  CreateShortcut "$SMPROGRAMS\SIGINAK PORTAL\Acil Harita.lnk" "$INSTDIR\ACIL_HARITA_WINDOWS.exe" "" "$INSTDIR\siginak-portal.ico"
  CreateShortcut "$SMPROGRAMS\SIGINAK PORTAL\Kaldir.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\SIGINAK PORTAL.lnk" "$INSTDIR\SIGINAK_WINDOWS.exe" "" "$INSTDIR\siginak-portal.ico"
SectionEnd

Section "LAN Guvenlik Duvari Izni (Telefon/Tablet Paylasimi)" SecFirewall
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="SIGINAK PORTAL LAN"'
  nsExec::ExecToLog 'netsh advfirewall firewall add rule name="SIGINAK PORTAL LAN" dir=in action=allow program="$INSTDIR\SIGINAK_WINDOWS.exe" enable=yes profile=private,domain'
SectionEnd

LangString DESC_SecMain ${LANG_TURKISH} "SIGINAK PORTAL ve bagimsiz Turkiye Acil Durum Haritasi uygulamalarini kurar."
LangString DESC_SecMain ${LANG_ENGLISH} "Installs SIGINAK PORTAL and standalone Turkey Emergency Map binaries."
LangString DESC_SecFirewall ${LANG_TURKISH} "Yerel ag (Wi-Fi/Hotspot) uzerinden telefon ve tablet baglantisi icin Windows Guvenlik Duvari izni ekler."
LangString DESC_SecFirewall ${LANG_ENGLISH} "Adds Windows Firewall inbound rule for local Wi-Fi/Hotspot device sharing."

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} $(DESC_SecMain)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecFirewall} $(DESC_SecFirewall)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  SetShellVarContext all
  nsExec::ExecToLog 'taskkill /F /IM SIGINAK_WINDOWS.exe /T'
  nsExec::ExecToLog 'taskkill /F /IM ACIL_HARITA_WINDOWS.exe /T'
  nsExec::ExecToLog 'netsh advfirewall firewall delete rule name="SIGINAK PORTAL LAN"'

  Delete "$DESKTOP\SIGINAK PORTAL.lnk"
  Delete "$SMPROGRAMS\SIGINAK PORTAL\SIGINAK PORTAL.lnk"
  Delete "$SMPROGRAMS\SIGINAK PORTAL\SIGINAK PORTAL (Web Tarayici Modu).lnk"
  Delete "$SMPROGRAMS\SIGINAK PORTAL\Acil Harita.lnk"
  Delete "$SMPROGRAMS\SIGINAK PORTAL\Kaldir.lnk"
  RMDir "$SMPROGRAMS\SIGINAK PORTAL"
  Delete "$INSTDIR\SIGINAK_WINDOWS.exe"
  Delete "$INSTDIR\ACIL_HARITA_WINDOWS.exe"
  Delete "$INSTDIR\siginak-portal.ico"
  Delete "$INSTDIR\KURULUM_OKU.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\SIGINAK_PORTAL"
  DeleteRegKey HKLM "Software\SIGINAK PORTAL"

  IfSilent skip_appdata
  MessageBox MB_ICONQUESTION|MB_YESNO "Yerel CA sertifikalari ve gecici onbellek (%APPDATA%\siginak-portal) silinsin mi?$\r$\n(USB diskinizdeki SIGINAK arsivlerine DOKUNULMAZ.)" IDNO skip_appdata
    RMDir /r "$APPDATA\siginak-portal"
  skip_appdata:
SectionEnd
