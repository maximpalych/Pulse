#ifndef PulseVersion
  #error Pass /DPulseVersion from BUILD.ps1
#endif
#ifndef PulseTestDir
  #define ReleaseDir "..\dist\1.0"
#else
  #define ReleaseDir PulseTestDir + "\input"
#endif

[Setup]
#ifdef PulseTestDir
AppId={{8F6A39C6-46E4-49CF-B98F-D1E0ED995066}
DefaultDirName={#PulseTestDir}\app
CreateUninstallRegKey=no
#else
DefaultDirName={localappdata}\Programs\Pulse
CreateUninstallRegKey=not IsPortable
AppId={{A7A2067C-7F2C-4D22-ABE8-021F11E49F0D}
#endif
AppName=Pulse
AppPublisher=maximpalych
AppVersion={#PulseVersion}
VersionInfoVersion={#PulseVersion}.0
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=no
UninstallDisplayIcon={app}\Pulse.exe
SetupIconFile={#ReleaseDir}\Pulse.ico
OutputDir={#ReleaseDir}
OutputBaseFilename=Pulse-{#PulseVersion}-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
#ifdef PulseTestDir
SetupMutex=PulseIsolatedTestSetup
#else
SetupMutex=PulseSetupA7A2067C
#endif
CloseApplications=no
RestartApplications=no
SetupLogging=no
Uninstallable=not IsPortable
#ifdef PulseSign
SignTool=pulsesign
SignedUninstaller=yes
#endif
AllowNoIcons=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

#ifndef PulseTestDir
[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked; Check: DesktopShortcutAvailable

#endif
[Files]
#ifdef PulseSign
Source: "{#ReleaseDir}\Pulse.exe"; DestDir: "{app}"; Flags: ignoreversion signonce
#else
Source: "{#ReleaseDir}\Pulse.exe"; DestDir: "{app}"; Flags: ignoreversion
#endif
Source: "{#ReleaseDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('README.md')
Source: "{#ReleaseDir}\README.ru.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('README.ru.md')
Source: "{#ReleaseDir}\CODE_OF_CONDUCT.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('CODE_OF_CONDUCT.md')
Source: "{#ReleaseDir}\ROADMAP.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('ROADMAP.md')

Source: "{#ReleaseDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('LICENSE')
Source: "{#ReleaseDir}\THIRD_PARTY.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('THIRD_PARTY.md')

Source: "{#ReleaseDir}\ARCHITECTURE.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('ARCHITECTURE.md')
Source: "{#ReleaseDir}\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('CHANGELOG.md')
Source: "{#ReleaseDir}\CHECKS.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('CHECKS.md')
Source: "{#ReleaseDir}\CONTRIBUTING.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('CONTRIBUTING.md')
Source: "{#ReleaseDir}\OPENWRT.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('OPENWRT.md')
Source: "{#ReleaseDir}\SECURITY.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('SECURITY.md')
Source: "{#ReleaseDir}\TELEMETRY.md"; DestDir: "{app}"; Flags: ignoreversion; Check: AllowDocument('TELEMETRY.md')

#ifndef PulseTestDir
[Icons]
Name: "{userprograms}\Pulse"; Filename: "{app}\Pulse.exe"; WorkingDir: "{app}"; Check: not IsPortable
Name: "{userdesktop}\Pulse"; Filename: "{app}\Pulse.exe"; WorkingDir: "{app}"; Tasks: desktopicon; Check: DesktopShortcutAvailable

#endif

[Run]
#ifdef PulseTestDir
  #define TrayTarget PulseTestDir + "\input\probe.exe"
#else
  #define TrayTarget "{app}\Pulse.exe"
Filename: "{app}\Pulse.exe"; Description: "{cm:LaunchProgram,Pulse}"; Flags: postinstall nowait skipifsilent; Check: OfferLaunch
#endif
Filename: "{#TrayTarget}"; Parameters: "--tray --resume"; WorkingDir: "{app}"; Flags: nowait runasoriginaluser; Check: ResumeTray

[Code]
var
  ResumeAfterUpdate: Boolean;

function ResumeTray: Boolean;
begin
  Result := ResumeAfterUpdate;
end;

function IsPortable: Boolean;
begin
  Result := ExpandConstant('{param:PULSELOCAL|0}') = '1';
end;

#ifndef PulseTestDir
function OfferLaunch: Boolean;
begin
  Result := (not IsPortable) and (not ResumeTray);
end;

function DesktopShortcutAvailable: Boolean;
begin
  Result := (not IsPortable) and not FileExists(ExpandConstant('{userdesktop}\Pulse.lnk'));
end;

#endif

// A manually opened setup file does not use the tray's manifest check.
// Compare the numeric PE versions before touching any installed files.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  AppMS, AppLS, SetupMS, SetupLS: Cardinal;
begin
  Result := '';
  ResumeAfterUpdate := False;
  if not GetVersionNumbers(ExpandConstant('{srcexe}'), SetupMS, SetupLS) then begin
    Result := 'Missing Pulse setup version.';
    Exit;
  end;
  if GetVersionNumbers(ExpandConstant('{app}\Pulse.exe'), AppMS, AppLS) then begin
    // Older updaters only pass /DIR and optionally /PULSELOCAL.
    // Infer a legacy update only for an existing, older Pulse binary.
    ResumeAfterUpdate := (ExpandConstant('{param:PULSEUPDATE|0}') = '1') or
      ((ExpandConstant('{param:DIR|}') <> '') and
       ((AppMS < SetupMS) or ((AppMS = SetupMS) and (AppLS < SetupLS))));
    if (AppMS > SetupMS) or ((AppMS = SetupMS) and (AppLS > SetupLS)) then begin
      if ActiveLanguage = 'russian' then
        Result := 'Уже установлена более новая версия Pulse.'
      else
        Result := 'A newer version of Pulse is already installed.';
    end;
  end;
end;

function AllowDocument(Name: String): Boolean;
begin
  Result := (not IsPortable) or (not FileExists(ExpandConstant('{app}\') + Name));
end;

function OwnsStartup(Value: String): Boolean;
begin
  Result := CompareText(Value, '"' + ExpandConstant('{app}\Pulse.exe') + '" --tray') = 0;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Value: String;
  RunKey: String;
begin
  if CurUninstallStep = usUninstall then begin
#ifdef PulseTestDir
    RunKey := ExpandConstant('{app}\..\startup-test.txt');
    Value := '"' + ExpandConstant('{app}\Pulse.exe') + '" --tray';
    if OwnsStartup(Value) and not OwnsStartup(Value + ' /other') and
       not OwnsStartup('"' + ExpandConstant('{app}\other\Pulse.exe') + '" --tray') then
      SaveStringToFile(RunKey, 'ok', False);
#else
    RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
    if RegQueryStringValue(HKCU, RunKey, 'Pulse', Value) then
      if OwnsStartup(Value) then
        RegDeleteValue(HKCU, RunKey, 'Pulse');
    if RegQueryStringValue(HKCU, RunKey, 'PulsePreview03', Value) then
      if OwnsStartup(Value) then
        RegDeleteValue(HKCU, RunKey, 'PulsePreview03');
#endif
  end;
end;
