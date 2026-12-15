; Purpose: One-click per-user installer for SVN Update Assistant (Inno Setup 6).
; Responsibility: Installing the portable exe into the per-user Programs
; folder (no administrator rights), creating Start Menu and optional desktop
; shortcuts, registering the uninstaller, and showing the custom app icon.
; Flow: Built by installer/build-installer.ps1 (locally and in CI). Uninstall
; removes the app-owned HKCU Run value; config.json and daily logs in the
; user's AppData folders are intentionally kept.

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#define MyAppName "SVN Update Assistant"
#define MyAppExeName "svn-update-assistant.exe"
#define MyAppPublisher "Ardi Putra"
#define MyAppURL "https://github.com/ardiputracode/svn-update-assistant"

[Setup]
; NOTE: AppId is a fixed GUID identifying this product; never change it, or
; upgrades/uninstalls will not recognize earlier installations.
AppId={{9549E34C-DA0F-43DD-90FF-163356B7397B}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppVerName={#MyAppName} {#AppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\SVN Update Assistant
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableWelcomePage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=SVN-Update-Assistant-Setup-{#AppVersion}
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\svn-update-assistant.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#MyAppName}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{userdesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch SVN Update Assistant"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; No uninstall-run entries: the HKCU Run cleanup lives in [Code] below.

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    // Remove only this app's autostart value; config.json and logs stay.
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'SVN Update Assistant');
  end;
end;
