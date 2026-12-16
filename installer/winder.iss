; Winder installer (U20, FR-67 ~ 69). Per-user install, no admin rights.
; Build: ISCC.exe /DAppVersion=0.4.0 /DSourceExe=..\target\release\winder.exe /DOutputDir=..\dist installer\winder.iss
; Output: winder-setup-v<version>-x64.exe

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\winder.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
AppId={{6F1E2B7A-4C3D-4E8A-9B21-57D0C3A9E4F1}
AppName=Winder
AppVersion={#AppVersion}
AppVerName=Winder {#AppVersion}
AppPublisher=knowgyu
AppPublisherURL=https://github.com/knowgyu/winder-explorer
AppSupportURL=https://github.com/knowgyu/winder-explorer/issues
AppUpdatesURL=https://github.com/knowgyu/winder-explorer/releases
DefaultDirName={localappdata}\Programs\Winder
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22621
OutputDir={#OutputDir}
OutputBaseFilename=winder-setup-v{#AppVersion}-x64
SetupIconFile=..\crates\winder-app\res\winder.ico
UninstallDisplayIcon={app}\winder.exe
UninstallDisplayName=Winder
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no
ShowLanguageDialog=no

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "winder.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Winder"; Filename: "{app}\winder.exe"
Name: "{userdesktop}\Winder"; Filename: "{app}\winder.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\winder.exe"; Description: "{cm:LaunchProgram,Winder}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Turn off the launch hotkey (stops the resident process and removes the HKCU Run value it owns).
Filename: "{app}\winder.exe"; Parameters: "--hotkey-off"; Flags: runhidden waituntilterminated; RunOnceId: "HotkeyOff"

[UninstallDelete]
Type: files; Name: "{app}\winder.exe.old-*"

[Code]
procedure StopWinder();
var
  Code: Integer;
begin
  { Running windows and the hotkey resident process hold winder.exe. Only copies in the install folder
    are stopped (a portable copy elsewhere keeps running). }
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "Get-Process winder -ErrorAction SilentlyContinue | ' +
    'Where-Object { $_.Path -eq ''' + ExpandConstant('{app}') + '\winder.exe'' } | Stop-Process -Force"',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

const
  WinEKey = 'Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}';
  WinECommand = 'Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command';
  WinEBackup = 'Software\Winder\WinE';

{ Win+E (U21): if it opens this install's winder.exe, restore the backed-up command (another app's) or remove the
  keys Winder created. Same rule as winder-shell win_e.rs disable. }
procedure RestoreWinE();
var
  Command, Previous: String;
begin
  if not RegQueryStringValue(HKCU, WinECommand, '', Command) then
    exit;
  if Pos(Lowercase(ExpandConstant('{app}\winder.exe')), Lowercase(Command)) = 0 then
    exit;
  if RegQueryStringValue(HKCU, WinEBackup, 'Command', Previous) then
  begin
    RegWriteStringValue(HKCU, WinECommand, '', Previous);
    if RegQueryStringValue(HKCU, WinEBackup, 'Delegate', Previous) then
      RegWriteStringValue(HKCU, WinECommand, 'DelegateExecute', Previous)
    else
      RegDeleteValue(HKCU, WinECommand, 'DelegateExecute');
  end
  else
  begin
    RegDeleteKeyIncludingSubkeys(HKCU, WinEKey + '\shell\opennewwindow');
    RegDeleteKeyIfEmpty(HKCU, WinEKey + '\shell');
    RegDeleteKeyIfEmpty(HKCU, WinEKey);
  end;
  RegDeleteKeyIncludingSubkeys(HKCU, WinEBackup);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopWinder();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopWinder();
    RestoreWinE();
  end;
  if CurUninstallStep = usPostUninstall then
  begin
    { Silent uninstall (also /SUPPRESSMSGBOXES) never deletes user data: only an explicit Yes does. }
    if (not UninstallSilent()) and
       (SuppressibleMsgBox('Winder 설정과 세션 기록도 지울까요?' + #13#10 +
              '(%APPDATA%\Winder, %LOCALAPPDATA%\Winder)', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES) then
    begin
      DelTree(ExpandConstant('{userappdata}\Winder'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\Winder'), True, True, True);
    end;
  end;
end;
