; psqc Windows installer (NSIS)
; 构建：makensis /DVERSION=2.9.0 /DSOURCE=<stage> /DOUTFILE=<output.exe> installer\psqc.nsi
; 默认按当前用户安装到 %LOCALAPPDATA%\Programs\psqc，不需要管理员权限。

Unicode true
!include "MUI2.nsh"
!include "StrFunc.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "2.9.0"
!endif
!ifndef SOURCE
  !define SOURCE "..\dist\installer-stage"
!endif
!ifndef OUTFILE
  !define OUTFILE "psqc-${VERSION}-windows-x64-setup.exe"
!endif

${StrStr}
${UnStrRep}

Name "psqc"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\psqc"
InstallDirRegKey HKCU "Software\psqc" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "psqc"
VIAddVersionKey /LANG=2052 "FileDescription" "psqc 工程脚手架安装程序"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "LegalCopyright" "MIT License"
VIAddVersionKey /LANG=2052 "CompanyName" "yxpil"

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "psqc 安装向导"
!define MUI_WELCOMEPAGE_TEXT "psqc 是一个快速创建规范工程结构的命令行工具。$\r$\n$\r$\n安装后会同时放入 templates/ 和可编辑的 TOML 配置，并自动把 psqc 加入当前用户的 PATH。$\r$\n$\r$\n点击“下一步”继续。"
!define MUI_FINISHPAGE_TITLE "psqc 安装完成"
!define MUI_FINISHPAGE_TEXT "psqc 已安装到：$\r$\n$INSTDIR$\r$\n$\r$\n安装程序已把该目录加入当前用户的 PATH。$\r$\n请打开一个新的终端窗口，输入 psqc --version 验证。"
!define MUI_FINISHPAGE_TEXT_LARGE

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

BrandingText "psqc ${VERSION}"

Function AddToPath
  ReadRegStr $0 HKCU "Environment" "Path"
  ${StrStr} $1 "$0" "$INSTDIR"
  StrCmp $1 "" path_missing
  Goto path_done

  path_missing:
    StrCmp $0 "" 0 path_append
    StrCpy $0 "$INSTDIR"
    Goto path_write

  path_append:
    StrCpy $2 "$0" 1 -1
    StrCmp $2 ";" 0 path_append_sep
    StrCpy $0 "$0$INSTDIR"
    Goto path_write

  path_append_sep:
    StrCpy $0 "$0;$INSTDIR"

  path_write:
    WriteRegExpandStr HKCU "Environment" "Path" "$0"
    ; 通知资源管理器环境变量已变化，新开的终端会读取到新 PATH。
    System::Call 'user32::SendMessageTimeoutW(i 0xffff, i 0, i 0, w "Environment", i 0, i 5000, *i .r1)'

  path_done:
FunctionEnd

Function un.RemoveFromPath
  ReadRegStr $0 HKCU "Environment" "Path"
  ${UnStrRep} $1 "$0" ";$INSTDIR" ""
  ${UnStrRep} $2 "$1" "$INSTDIR;" ""
  ${UnStrRep} $3 "$2" "$INSTDIR" ""
  WriteRegExpandStr HKCU "Environment" "Path" "$3"
  System::Call 'user32::SendMessageTimeoutW(i 0xffff, i 0, i 0, w "Environment", i 0, i 5000, *i .r1)'
FunctionEnd

Section "psqc" SecMain
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${SOURCE}\psqc.exe"
  File "${SOURCE}\psqc.toml"
  File "${SOURCE}\dependencies.toml"
  File "${SOURCE}\errors.toml"
  File "${SOURCE}\README.md"
  File "${SOURCE}\LICENSE"

  ; 模板与配置放在 exe 同目录，安装后用户可以直接修改，不需要重新编译。
  SetOutPath "$INSTDIR\templates"
  File /r "${SOURCE}\templates\*.*"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\psqc" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "DisplayName" "psqc"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "Publisher" "yxpil"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "DisplayIcon" "$INSTDIR\psqc.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc" "EstimatedSize" "$0"

  Call AddToPath
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Call un.RemoveFromPath

  Delete "$INSTDIR\psqc.exe"
  Delete "$INSTDIR\psqc.toml"
  Delete "$INSTDIR\dependencies.toml"
  Delete "$INSTDIR\errors.toml"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$INSTDIR\templates"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\psqc"
  DeleteRegKey HKCU "Software\psqc"
SectionEnd
