; Purpose: One-click per-user installer for SVN Update Assistant (Inno Setup 6).
; Responsibility: Installing the portable exe into the per-user Programs
; folder (no administrator rights), creating Start Menu and optional desktop
; shortcuts, registering the uninstaller, and showing the custom app icon.
; Flow: Built by installer/build-installer.ps1 (locally and in CI). The app's
; self-update runs this Setup silently for installer-managed copies after
; leaving a relaunch marker in the registry (holding --minimized for an
; autostart launch); Setup consumes the marker and relaunches the app from
; [Code] below, refreshing the uninstall entry/uninstaller.
; Uninstall first force-terminates any running app instance (including a
; tray-resident or portable one), then removes the app-owned HKCU Run value
; and, only when the user ticks the opt-in checkbox in the uninstall prompt,
; config.json and daily logs in the user's AppData folder. Silent uninstall
; keeps them.

#ifndef AppVersion
  #define AppVersion "0.4.0"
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
; Interactive installs launch here. Silent self-updates skip this entry
; (skipifsilent) and relaunch from CurStepChanged in [Code] instead.
Filename: "{app}\{#MyAppExeName}"; Description: "Launch SVN Update Assistant"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; No uninstall-run entries: the HKCU Run cleanup lives in [Code] below.

[Code]
var
  DeleteUserDataOnUninstall: Boolean;
  UpdateRelaunchPending: Boolean;
  UpdateRelaunchParams: String;

// Consumes the relaunch marker the in-app updater leaves in the registry
// before running this Setup silently. The marker holds the arguments for
// relaunching the app after install ("" or "--minimized"). Deleting it
// here means a later manual Setup run never relaunches by accident.
function InitializeSetup: Boolean;
begin
  Result := True;
  UpdateRelaunchParams := '';
  UpdateRelaunchPending := RegQueryStringValue(HKEY_CURRENT_USER,
    'Software\SVN Update Assistant\Update', 'RelaunchAfterUpdate',
    UpdateRelaunchParams);
  if UpdateRelaunchPending then
    RegDeleteValue(HKEY_CURRENT_USER,
      'Software\SVN Update Assistant\Update', 'RelaunchAfterUpdate');
end;

// Force-terminates every running SVN Update Assistant process before the
// uninstaller removes files. CloseApplications only covers Setup installs,
// and a tray-resident instance intercepts a graceful close by hiding to
// the tray instead of exiting, so only a forced termination releases the
// installed exe. Killing by image name also stops instances started from
// another location (e.g. a portable copy), which would otherwise keep the
// app alive after uninstall. A missing process is not an error.
procedure TerminateRunningApp;
var
  ResultCode: Integer;
begin
  Exec('taskkill.exe', '/F /IM "{#MyAppExeName}"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

// Asks, before uninstalling starts, whether config.json and the daily
// logs in AppData should also be deleted. The opt-in checkbox is left
// unticked by default, so user data is kept unless the user ticks it.
// Cancelling this prompt aborts the uninstall. Silent uninstall never
// shows the prompt and always keeps the user data. Either way, a confirmed
// uninstall first terminates the running app so its files are unlocked.
function InitializeUninstall: Boolean;
var
  Form: TSetupForm;
  Description: TNewStaticText;
  CheckBox: TNewCheckBox;
  UninstallButton: TNewButton;
  CancelButton: TNewButton;
  ButtonWidth: Integer;
  Choice: Integer;
begin
  Result := True;
  DeleteUserDataOnUninstall := False;

  // Never delete user data without asking: skip the prompt when silent,
  // but still stop the running app before any file is removed.
  if UninstallSilent then
  begin
    TerminateRunningApp;
    Exit;
  end;

  Form := CreateCustomForm(420, 180, False, True);
  try
    Form.Caption := 'Uninstall SVN Update Assistant';

    Description := TNewStaticText.Create(Form);
    Description.Parent := Form;
    Description.Left := ScaleX(12);
    Description.Top := ScaleY(12);
    Description.Width := Form.ClientWidth - ScaleX(24);
    Description.AutoSize := False;
    Description.WordWrap := True;
    Description.Caption := 'Your configuration and logs are stored in AppData. '
      + 'Tick the box below to permanently delete them as part of the uninstall. '
      + 'Leave it unticked to keep them for a future installation.';
    Description.AdjustHeight;

    CheckBox := TNewCheckBox.Create(Form);
    CheckBox.Parent := Form;
    CheckBox.Left := ScaleX(12);
    CheckBox.Top := Description.Top + Description.Height + ScaleY(12);
    CheckBox.Width := Form.ClientWidth - ScaleX(24);
    CheckBox.Height := ScaleY(17);
    CheckBox.Caption := 'Also delete configuration and logs';
    CheckBox.Checked := False;

    UninstallButton := TNewButton.Create(Form);
    UninstallButton.Parent := Form;
    UninstallButton.Caption := 'Uninstall';
    UninstallButton.ModalResult := mrOk;
    UninstallButton.Default := True;

    CancelButton := TNewButton.Create(Form);
    CancelButton.Parent := Form;
    CancelButton.Caption := 'Cancel';
    CancelButton.ModalResult := mrCancel;
    CancelButton.Cancel := True;

    ButtonWidth := Form.CalculateButtonWidth([UninstallButton.Caption, CancelButton.Caption]);
    UninstallButton.Width := ButtonWidth;
    CancelButton.Width := ButtonWidth;
    UninstallButton.Height := ScaleY(23);
    CancelButton.Height := ScaleY(23);
    CancelButton.Left := Form.ClientWidth - ScaleX(12) - ButtonWidth;
    CancelButton.Top := Form.ClientHeight - ScaleY(23 + 12);
    UninstallButton.Left := CancelButton.Left - ScaleX(6) - ButtonWidth;
    UninstallButton.Top := CancelButton.Top;

    Form.ActiveControl := CheckBox;

    Choice := Form.ShowModal();
    Result := Choice = mrOk;
    if Result then
    begin
      DeleteUserDataOnUninstall := CheckBox.Checked;
      // The user confirmed the uninstall; stop the (possibly
      // tray-resident) app now so its files are no longer locked when
      // deletion begins. Cancelling above skips this and aborts.
      TerminateRunningApp;
    end;
  finally
    Form.Free();
  end;
end;

// Relaunches the app after a silent in-app update. The updater runs this
// Setup with /VERYSILENT and /RELAUNCH=1 (plus /MINIMIZED=1 when the update
// started from an autostart launch); the interactive [Run] entry is skipped
// in silent mode, so without this step the app would stay closed after
// updating. Manual Setup runs pass neither parameter and are unaffected.
// Relaunches the app after a silent in-app update, using the marker
// InitializeSetup consumed from the registry. The interactive [Run]
// entry is skipped in silent mode, so without this step the app would
// stay closed after updating. Manual Setup runs find no marker and are
// unaffected.
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if (CurStep = ssPostInstall) and UpdateRelaunchPending then
    Exec(ExpandConstant('{app}\{#MyAppExeName}'), UpdateRelaunchParams, '',
      SW_SHOW, ewNoWait, ResultCode);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    // Always remove only this app's autostart value.
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'SVN Update Assistant');

    // Delete config and logs only when the user opted in at the
    // uninstall prompt. Both live in the Roaming AppData folder:
    // dirs::config_dir() and dirs::data_dir() resolve there on Windows.
    if DeleteUserDataOnUninstall then
      DelTree(ExpandConstant('{userappdata}') + '\svn-update-assistant', True, True, True);
  end;
end;
