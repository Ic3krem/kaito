; Kaito installer (Inno Setup 6). Built by tools\pack-release.ps1 from out\release\Kaito; per-user, no admin.
#ifndef Version
  #error Pass /DVersion=x.y.z (pack-release.ps1 does)
#endif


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

[InstallDelete]
; the 1.0 launcher; kaito.exe starts Kaito.Core itself now
Type: files; Name: "{app}\start-kaito.ps1"

[Files]
Source: "..\out\release\Kaito\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{userprograms}\Kaito"; Filename: "{app}\kaito.exe"; WorkingDir: "{app}"; IconFilename: "{app}\kaito.ico"
Name: "{userdesktop}\Kaito"; Filename: "{app}\kaito.exe"; WorkingDir: "{app}"; IconFilename: "{app}\kaito.ico"; Tasks: desktopicon

[Registry]
; kaito.exe starts Kaito.Core itself, hidden. Same value the menu's "Start with Windows" switch writes, so the switch shows it as on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Kaito"; ValueData: """{app}\kaito.exe"""; Tasks: startup
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Kaito"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\kaito.exe"; WorkingDir: "{app}"; Description: "Start Kaito"; Flags: postinstall nowait skipifsilent
; Kaito's own update (kaito-notch/src/update.rs) installs silently and wants Kaito back
Filename: "{app}\kaito.exe"; WorkingDir: "{app}"; Flags: nowait; Check: Relaunch

[Code]
function Relaunch(): Boolean;
begin
  Result := WizardSilent() and (ExpandConstant('{param:relaunch|0}') = '1');
end;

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
