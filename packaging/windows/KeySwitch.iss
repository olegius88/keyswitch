#ifndef MyAppVersion
  #error MyAppVersion is required
#endif
#ifndef SourceDir
  #error SourceDir is required
#endif
#ifndef OutputDir
  #error OutputDir is required
#endif
#ifndef SetupIcon
  #error SetupIcon is required
#endif
; x64 (the default), arm64 or x86. The x64 installer also installs on Windows 11 on Arm,
; where the program runs under emulation; the arm64 one installs only there. The x86 one,
; for 32-bit Windows, installs wherever x86 code runs and in 32-bit mode: a 64-bit mode
; that matched 32-bit Windows would make Setup stop there with an error.
#ifndef Arch
  #define Arch "x64"
#endif
#if Arch == "arm64"
  #define ArchitecturesSupported "arm64"
  #define ArchitecturesIn64BitMode "arm64"
#elif Arch == "x64"
  #define ArchitecturesSupported "x64compatible"
  #define ArchitecturesIn64BitMode "x64compatible"
#elif Arch == "x86"
  #define ArchitecturesSupported "x86compatible"
  #define ArchitecturesIn64BitMode ""
#else
  #error Arch must be x64, arm64 or x86
#endif

[Setup]
AppId={{8E630D23-C19A-4B31-9D59-0F75F925BB95}
AppName=KeySwitch
AppVersion={#MyAppVersion}
AppPublisher=Oleg Shevchuk
AppPublisherURL=https://github.com/olegius88/keyswitch
AppSupportURL=https://github.com/olegius88/keyswitch/issues
AppUpdatesURL=https://github.com/olegius88/keyswitch/releases
DefaultDirName={localappdata}\Programs\KeySwitch
DefaultGroupName=KeySwitch
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=KeySwitch-Setup-{#MyAppVersion}-{#Arch}
SetupIconFile={#SetupIcon}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed={#ArchitecturesSupported}
ArchitecturesInstallIn64BitMode={#ArchitecturesIn64BitMode}
UninstallDisplayIcon={app}\resources\keyswitch.ico
VersionInfoVersion={#MyAppVersion}.0
VersionInfoCompany=Oleg Shevchuk
VersionInfoDescription=KeySwitch installer
VersionInfoProductName=KeySwitch
VersionInfoProductVersion={#MyAppVersion}

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные ярлыки:"; Flags: unchecked

; The Rust program is one executable and its resources folder, and it carries no library of its own. What a Python release
; (up to 0.66.2) left in the install folder is removed on an update over it, whichever release that was: its runtime and
; libraries by their kind, its own folders by name. Any other folder the person picks keeps its files: they are not ours.
; The settings and data live in %APPDATA% and are not touched.
[InstallDelete]
Type: filesandordirs; Name: "{app}\keyswitch"; Check: HoldsPythonRelease
Type: filesandordirs; Name: "{app}\PIL"; Check: HoldsPythonRelease
Type: filesandordirs; Name: "{app}\licenses"; Check: HoldsPythonRelease
Type: files; Name: "{app}\*.dll"; Check: HoldsPythonRelease
Type: files; Name: "{app}\*.pyd"; Check: HoldsPythonRelease
Type: files; Name: "{app}\*.zip"; Check: HoldsPythonRelease
Type: files; Name: "{app}\*.md"; Check: HoldsPythonRelease

[Files]
Source: "{#SourceDir}\KeySwitch.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\resources\*"; DestDir: "{app}\resources"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\KeySwitch"; Filename: "{app}\KeySwitch.exe"; IconFilename: "{app}\resources\keyswitch.ico"
Name: "{autodesktop}\KeySwitch"; Filename: "{app}\KeySwitch.exe"; IconFilename: "{app}\resources\keyswitch.ico"; Tasks: desktopicon; Check: not IsKeySwitchAutoUpdate

[Run]
Filename: "{app}\KeySwitch.exe"; Description: "Запустить KeySwitch"; Flags: nowait postinstall skipifsilent
Filename: "{app}\KeySwitch.exe"; Parameters: "--hidden"; Flags: nowait skipifnotsilent; Check: IsKeySwitchAutoUpdate

[Code]
const
  // The single-instance mutex of the running application (constants::MUTEX_NAME of ks-win).
  KeySwitchMutex = 'Local\io.github.olegius88.KeySwitch';
  // An update is installed by the application, which shuts itself down after starting it.
  UpdateExitGraceMilliseconds = 10000;
  ForcedExitWaitMilliseconds = 5000;
  // Windows releases the files of a process a moment after its handles.
  FileReleaseMilliseconds = 500;
  // A killed program's file can stay in use a little longer than its mutex: the uninstaller waits up to ten seconds for it.
  ExeReleaseTries = 40;
  ExeReleasePollMilliseconds = 250;
  PollMilliseconds = 100;

var
  // Whether the install folder holds a Python release: looked up once, before the first file of it is deleted.
  PythonReleaseFound: Boolean;

function HoldsPythonRelease: Boolean;
begin
  Result := PythonReleaseFound;
end;

function FindPythonRelease: Boolean;
var
  Found: TFindRec;
begin
  Result := FileExists(ExpandConstant('{app}\KeySwitch.exe')) and FindFirst(ExpandConstant('{app}\python3*.dll'), Found);
  if Result then
    FindClose(Found);
end;

function IsKeySwitchAutoUpdate: Boolean;
begin
  Result := CompareText(
    ExpandConstant('{param:KEYSWITCHUPDATE|0}'),
    '1') = 0;
end;

function WaitForKeySwitchToExit(Milliseconds: Integer): Boolean;
var
  Waited: Integer;
begin
  Waited := 0;
  while CheckForMutexes(KeySwitchMutex) and (Waited < Milliseconds) do
  begin
    Sleep(PollMilliseconds);
    Waited := Waited + PollMilliseconds;
  end;
  Result := not CheckForMutexes(KeySwitchMutex);
end;

// Restart Manager closes only programs that answer the request to end the session;
// KeySwitch lives in the tray and its window only hides, so a running KeySwitch kept
// its files and the installation stopped with exit code 5.
procedure StopKeySwitch(GraceMilliseconds: Integer);
var
  ResultCode: Integer;
begin
  if not CheckForMutexes(KeySwitchMutex) then
    Exit;
  if not WaitForKeySwitchToExit(GraceMilliseconds) then
  begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM KeySwitch.exe', '', SW_HIDE,
      ewWaitUntilTerminated, ResultCode);
    WaitForKeySwitchToExit(ForcedExitWaitMilliseconds);
  end;
  Sleep(FileReleaseMilliseconds);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if IsKeySwitchAutoUpdate then
    StopKeySwitch(UpdateExitGraceMilliseconds)
  else
    StopKeySwitch(0);
  PythonReleaseFound := FindPythonRelease;
  Result := '';
end;

// Right after the program is killed its file can still be in use; an uninstaller that tried to delete it then left
// KeySwitch.exe and its folder behind. The file is deleted here, as soon as Windows lets go of it.
procedure DeleteKeySwitchExe;
var
  Exe: String;
  Tries: Integer;
begin
  Exe := ExpandConstant('{app}\KeySwitch.exe');
  Tries := 0;
  while FileExists(Exe) and not DeleteFile(Exe) and (Tries < ExeReleaseTries) do
  begin
    Log('KeySwitch.exe is still in use, waiting for it');
    Sleep(ExeReleasePollMilliseconds);
    Tries := Tries + 1;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopKeySwitch(0);
    DeleteKeySwitchExe;
    RegDeleteValue(
      HKEY_CURRENT_USER,
      'Software\Microsoft\Windows\CurrentVersion\Run',
      'KeySwitch');
  end;
end;
