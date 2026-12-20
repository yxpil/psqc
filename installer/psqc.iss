; psqc Windows installer (Inno Setup 6)
; 构建：ISCC.exe /DMyAppVersion=2.9.0 /DSourceDir=<stage> /DOutputDir=<out> /DOutputBaseFilename=<name> installer\psqc.iss
; 默认按当前用户安装到 %LOCALAPPDATA%\Programs\psqc，不需要管理员权限。

#ifndef MyAppVersion
  #define MyAppVersion "2.9.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\installer-stage"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "psqc-" + MyAppVersion + "-windows-x64-inno-setup"
#endif
#ifndef LanguageFile
  #define LanguageFile "ChineseSimplified.isl"
#endif

[Setup]
AppId={{6C1F4B52-6E0B-4B7A-9A5E-2D8A0C3B7F11}
AppName=psqc
AppVersion={#MyAppVersion}
AppVerName=psqc {#MyAppVersion}
AppPublisher=yxpil
AppPublisherURL=https://github.com/yxpil/psqc
AppSupportURL=https://github.com/yxpil/psqc/issues
AppUpdatesURL=https://github.com/yxpil/psqc/releases
DefaultDirName={localappdata}\Programs\psqc
DefaultGroupName=psqc
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
UninstallDisplayIcon={app}\psqc.exe
UninstallDisplayName=psqc {#MyAppVersion}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupLogging=yes
LicenseFile={#SourceDir}\LICENSE

[Languages]
Name: "chinesesimp"; MessagesFile: "{#LanguageFile}"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#SourceDir}\psqc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\psqc.toml"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\dependencies.toml"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\errors.toml"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\templates\*"; DestDir: "{app}\templates"; Flags: ignoreversion recursesubdirs createallsubdirs

[Run]
Filename: "{cmd}"; Parameters: "/k ""{app}\psqc.exe"" --version"; Description: "打开命令行验证 psqc"; Flags: postinstall nowait skipifsilent unchecked

[UninstallDelete]
Type: filesandordirs; Name: "{app}\templates"

[Code]
const
  EnvironmentKey = 'Environment';

function NormalizePath(Value: string): string;
begin
  Result := Uppercase(Trim(Value));
  while (Length(Result) > 0) and (Result[Length(Result)] = ';') do
    Delete(Result, Length(Result), 1);
end;

function NeedsAddPath(Param: string): Boolean;
var
  PathValue: string;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', PathValue) then
  begin
    Result := True;
    Exit;
  end;
  if Trim(PathValue) = '' then
  begin
    Result := True;
    Exit;
  end;
  Result := Pos(';' + NormalizePath(Param) + ';', ';' + NormalizePath(PathValue) + ';') = 0;
end;

procedure AddToPath();
var
  PathValue: string;
  AppDir: string;
begin
  AppDir := ExpandConstant('{app}');
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', PathValue) then
    PathValue := '';
  if Trim(PathValue) = '' then
    PathValue := AppDir
  else if NeedsAddPath(AppDir) then
  begin
    if Copy(PathValue, Length(PathValue), 1) = ';' then
      PathValue := PathValue + AppDir
    else
      PathValue := PathValue + ';' + AppDir;
  end;
  RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', PathValue);
end;

procedure RemoveFromPath();
var
  PathValue: string;
  AppDir: string;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', PathValue) then
    Exit;
  AppDir := ExpandConstant('{app}');
  StringChangeEx(PathValue, ';' + AppDir, '', True);
  StringChangeEx(PathValue, AppDir + ';', '', True);
  StringChangeEx(PathValue, AppDir, '', True);
  RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', PathValue);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    AddToPath();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath();
end;
