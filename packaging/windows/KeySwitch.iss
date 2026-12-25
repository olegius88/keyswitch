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
; A portable copy unpacked right onto a stick is updated there; refused, the update ended with the program closed.
AllowRootDirectory=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=KeySwitch-Setup-{#MyAppVersion}-{#Arch}
SetupIconFile={#SetupIcon}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed={#ArchitecturesSupported}
ArchitecturesInstallIn64BitMode={#ArchitecturesIn64BitMode}
; An update of a portable copy leaves nothing outside its folder, and no uninstaller in it.
Uninstallable=not IsPortableUpdate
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

; The program goes last: an installation broken off before it leaves the old one, which finds the update again. The new one
; beside old resources took itself for updated.
[Files]
Source: "{#SourceDir}\resources\*"; DestDir: "{app}\resources"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\KeySwitch.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\KeySwitch"; Filename: "{app}\KeySwitch.exe"; IconFilename: "{app}\resources\keyswitch.ico"; Check: not IsPortableUpdate
Name: "{autodesktop}\KeySwitch"; Filename: "{app}\KeySwitch.exe"; IconFilename: "{app}\resources\keyswitch.ico"; Tasks: desktopicon; Check: not IsKeySwitchAutoUpdate

[Run]
Filename: "{app}\KeySwitch.exe"; Description: "Запустить KeySwitch"; Flags: nowait postinstall skipifsilent
Filename: "{app}\KeySwitch.exe"; Parameters: "--hidden"; Flags: nowait skipifnotsilent; Check: IsKeySwitchAutoUpdate

[Code]
const
  // The single-instance mutex of the running application (constants::MUTEX_NAME of ks-win).
  KeySwitchMutex = 'Local\io.github.olegius88.KeySwitch';
  // The programs that start with Windows for this user.
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  // An update is installed by the application, which shuts itself down after starting it.
  UpdateExitGraceMilliseconds = 10000;
  ForcedExitWaitMilliseconds = 5000;
  // Windows releases the files of a process a moment after its handles.
  FileReleaseMilliseconds = 500;
  // A killed program's file can stay in use a little longer than its mutex: the uninstaller waits up to ten seconds for it.
  ExeReleaseTries = 40;
  ExeReleasePollMilliseconds = 250;
  PollMilliseconds = 100;
  // How long a silent update waits for a file another program holds.
  HeldFilesWaitMilliseconds = 30000;
  HeldFilesPollMilliseconds = 1000;

var
  // Whether the install folder holds a Python release: looked up once, before the first file of it is deleted.
  PythonReleaseFound: Boolean;
  // The program a silent update stopped, until its files are in place: started again if they never are.
  StoppedExe: String;

// The program updates its portable copy, in the folder /DIR names (PORTABLE_INSTALLER_ARGUMENT of ks-updates).
function IsPortableUpdate: Boolean;
begin
  Result := CompareText(
    ExpandConstant('{param:KEYSWITCHPORTABLE|0}'),
    '1') = 0;
end;

function HoldsPythonRelease: Boolean;
begin
  Result := PythonReleaseFound;
end;

function FindPythonRelease: Boolean;
var
  Found: TFindRec;
begin
  // The folder of a portable copy is the user's: what else lies in it is not ours to delete.
  Result := not IsPortableUpdate and FileExists(ExpandConstant('{app}\KeySwitch.exe')) and FindFirst(ExpandConstant('{app}\python3*.dll'), Found);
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

// Whether no other program holds a file of the folder: one held (by a backup, an antivirus) cannot be replaced.
function FilesAreFree(Folder, Mask: String): Boolean;
var
  Found: TFindRec;
  Stream: TFileStream;
begin
  Result := True;
  if not FindFirst(Folder + '\' + Mask, Found) then
    Exit;
  try
    repeat
      if (Found.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then
      begin
        if (Found.Name <> '.') and (Found.Name <> '..') then
          Result := FilesAreFree(Folder + '\' + Found.Name, Mask);
      end
      else
        try
          Stream := TFileStream.Create(Folder + '\' + Found.Name, fmOpenReadWrite or fmShareExclusive);
          Stream.Free;
        except
          Log('In use: ' + Folder + '\' + Found.Name + ': ' + GetExceptionMessage);
          Result := False;
        end;
    until not Result or not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

// The files of [Files]; the others of the folder the person picked are not ours.
function KeySwitchFilesAreFree: Boolean;
begin
  Result := FilesAreFree(ExpandConstant('{app}'), 'KeySwitch.exe') and FilesAreFree(ExpandConstant('{app}\resources'), '*');
end;

// Nobody answers "try again" for a silent update: it waits for the files itself, before it touches any of them.
function WaitForFiles: Boolean;
var
  Waited: Integer;
begin
  Waited := 0;
  Result := KeySwitchFilesAreFree;
  while not Result and (Waited < HeldFilesWaitMilliseconds) do
  begin
    Sleep(HeldFilesPollMilliseconds);
    Waited := Waited + HeldFilesPollMilliseconds;
    Result := KeySwitchFilesAreFree;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if IsKeySwitchAutoUpdate then
    StopKeySwitch(UpdateExitGraceMilliseconds)
  else
    StopKeySwitch(0);
  PythonReleaseFound := FindPythonRelease;
  Result := '';
  if IsKeySwitchAutoUpdate then
  begin
    StoppedExe := ExpandConstant('{app}\KeySwitch.exe');
    if not WaitForFiles then
      Result := 'Файлы KeySwitch заняты другой программой';
  end;
end;

// The models and word lists as the releases up to 0.86 kept them, which the tables beside them (*.kst) replaced. They go
// only once the new program is in its place: an installation broken off before it starts the old one, which reads them.
procedure DeleteReplacedModels;
var
  Resources: String;
begin
  Resources := ExpandConstant('{app}\resources\');
  DeleteFile(Resources + 'identifiers.json');
  DeleteFile(Resources + 'lexicon-supplement-ru_RU.json');
  DeleteFile(Resources + 'typo-frequency-en_US.bin');
  DeleteFile(Resources + 'typo-frequency-ru_RU.bin');
  DeleteFile(Resources + 'models\en_US.lm');
  DeleteFile(Resources + 'models\ru_RU.lm');
  DeleteFile(Resources + 'models\layout_intent_v1.ksm');
  DeleteFile(Resources + 'models\ortho_v1.json');
  DeleteFile(Resources + 'models\context_policy_v1.json');
  DeleteFile(Resources + 'models\prefix_policy_v1.json');
  DeleteFile(Resources + 'models\context-term-frequency.json');
  DeleteFile(Resources + 'models\context-alnum-frequency.json');
  DeleteFile(Resources + 'models\context-short-frequency.json');
  DeleteFile(Resources + 'models\context-capitals-frequency.json');
  DeleteFile(Resources + 'models\double-capitals-frequency.json');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    StoppedExe := '';
    DeleteReplacedModels;
  end;
end;

// The program quits as soon as it has started the update of its portable copy, and Setup may give up before it prepares anything.
function InitializeSetup: Boolean;
begin
  if IsPortableUpdate then
    StoppedExe := AddBackslash(ExpandConstant('{param:DIR|}')) + 'KeySwitch.exe';
  Result := True;
end;

// An update that did not come to its end left the user without KeySwitch until the next logon, with no word of it.
procedure DeinitializeSetup;
var
  ResultCode: Integer;
begin
  // One that is still quitting would take the new start for a second one.
  if (StoppedExe <> '') and FileExists(StoppedExe) and WaitForKeySwitchToExit(UpdateExitGraceMilliseconds) then
    Exec(StoppedExe, '--hidden', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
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

// The program that starts with Windows: its path is quoted where it has a space.
function AutostartProgram: String;
var
  Command: String;
begin
  Result := '';
  if not RegQueryStringValue(HKEY_CURRENT_USER, RunKey, 'KeySwitch', Command) then
    Exit;
  if Copy(Command, 1, 1) = '"' then
  begin
    Delete(Command, 1, 1);
    Result := Copy(Command, 1, Pos('"', Command) - 1);
  end
  else
    Result := Copy(Command, 1, Pos(' ', Command + ' ') - 1);
end;

// A portable copy the user made start with Windows goes on starting when the installed one is removed.
procedure RemoveAutostart;
var
  Started: String;
begin
  Started := AutostartProgram;
  if (CompareText(Started, ExpandConstant('{app}\KeySwitch.exe')) = 0) or not FileExists(Started) then
    RegDeleteValue(HKEY_CURRENT_USER, RunKey, 'KeySwitch');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopKeySwitch(0);
    DeleteKeySwitchExe;
    RemoveAutostart;
  end;
end;
