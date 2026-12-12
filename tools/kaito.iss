; Kaito installer (Inno Setup 6). Built by tools\pack-release.ps1 from out\release\Kaito; per-user, no admin.
#ifndef Version
  #error Pass /DVersion=x.y.z (pack-release.ps1 does)
#endif

; Quotes are doubled because Launch is used inside quoted Inno values.
#define Launch '-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File ""{app}\start-kaito.ps1""'

[Setup]
AppId={{7C3F2A1E-5B9D-4E8A-9C61-0D4B2E8F7A35}
AppName=Kaito
AppVersion={#Version}
AppPublisher=Kaito contributors
AppPublisherURL=https://github.com/Ic3krem/kaito
DefaultDirName={localappdata}\Programs\Kaito
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\out\release
OutputBaseFilename=Kaito-{#Version}-Setup
SetupIconFile=..\assets\kaito.ico
UninstallDisplayIcon={app}\kaito.ico
LicenseFile=..\LICENSE
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"
Name: startup; Description: "Start Kaito when Windows starts"; Flags: unchecked

[Files]
Source: "..\out\release\Kaito\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{userprograms}\Kaito"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "{#Launch}"; WorkingDir: "{app}"; IconFilename: "{app}\kaito.ico"
Name: "{userdesktop}\Kaito"; Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "{#Launch}"; WorkingDir: "{app}"; IconFilename: "{app}\kaito.ico"; Tasks: desktopicon

[Registry]
; Same value the menu's "Start with Windows" switch writes, so the switch shows it as on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Kaito"; ValueData: "powershell.exe {#Launch}"; Tasks: startup
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Kaito"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "{#Launch}"; WorkingDir: "{app}"; Description: "Start Kaito"; Flags: postinstall nowait runhidden skipifsilent

[Code]
// Files in use can't be replaced: stop the notch and core (and core's agents child) first. Data in %APPDATA%\Kaito stays.
procedure StopKaito();
var Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM kaito.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /T /IM Kaito.Core.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopKaito();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then StopKaito();
end;
