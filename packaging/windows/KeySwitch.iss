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

[CustomMessages]
russian.UpdateFailed=KeySwitch не обновился до версии {#MyAppVersion}
english.UpdateFailed=KeySwitch was not updated to version {#MyAppVersion}
russian.FilesHeld=Файлы KeySwitch нельзя заменить: их держит другая программа или на это нет прав.
english.FilesHeld=The files of KeySwitch cannot be replaced: another program holds them, or there is no right to.
russian.PreviousNotKept=Не удалось сохранить прежнюю версию на время обновления: возможно, на диске нет места.
english.PreviousNotKept=The previous version could not be kept for the time of the update: the disk may be full.
russian.ProgramGone=Файл новой версии исчез сразу после установки. Обычно его удаляет антивирус.
english.ProgramGone=The file of the new version disappeared right after it was installed. As a rule an antivirus removes it.
russian.DoesNotRun=Новая версия не заработала на этом компьютере.
english.DoesNotRun=The new version did not start working on this computer.
russian.NotFinished=Установка прервалась.
english.NotFinished=The installation was broken off.
russian.PreviousWorks=Прежняя версия возвращена и работает.
english.PreviousWorks=The previous version is back and works.
russian.PreviousLost=Вернуть прежнюю версию не удалось: KeySwitch сейчас не работает.
english.PreviousLost=The previous version could not be brought back: KeySwitch is not running now.
russian.WhatToDo=Разрешите KeySwitch в антивирусе и поставьте новую версию со страницы выпуска.
english.WhatToDo=Allow KeySwitch in your antivirus and install the new version from the release page.
russian.OpenRelease=Открыть страницу выпуска
english.OpenRelease=Open the release page
russian.CloseMessage=Закрыть
english.CloseMessage=Close

; The program goes last: an installation broken off before it leaves the old one, which finds the update again. The new one
; beside old resources took itself for updated.
[Files]
Source: "{#SourceDir}\resources\*"; DestDir: "{app}\resources"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\KeySwitch.exe"; DestDir: "{app}"; Flags: ignoreversion

; Left by an update the computer went off in.
[UninstallDelete]
Type: filesandordirs; Name: "{app}\KeySwitch-update"

[Icons]
Name: "{group}\KeySwitch"; Filename: "{app}\KeySwitch.exe"; IconFilename: "{app}\resources\keyswitch.ico"; Check: not IsPortableUpdate
Name: "{autodesktop}\KeySwitch"; Filename: "{app}\KeySwitch.exe"; IconFilename: "{app}\resources\keyswitch.ico"; Tasks: desktopicon; Check: not IsKeySwitchAutoUpdate and not IsPortableUpdate

[Run]
Filename: "{app}\KeySwitch.exe"; Description: "Запустить KeySwitch"; Flags: nowait postinstall skipifsilent

[Code]
const
  // The single-instance mutex of the running application (constants::MUTEX_NAME of ks-win).
  KeySwitchMutex = 'Local\io.github.olegius88.KeySwitch';
  // The programs that start with Windows for this user.
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  // What Windows shows among the installed programs (AppId).
  InstalledKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{8E630D23-C19A-4B31-9D59-0F75F925BB95}_is1';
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
  // Beside the program: the previous version, until the new one works. The program tries a new version in this folder before
  // it starts the update (UPDATE_FOLDER_NAME of ks-updates).
  UpdateFolderName = 'KeySwitch-update';
  // How long the new program may take to start: an antivirus reads it first.
  StartWaitMilliseconds = 60000;
  // An antivirus that judges the new program late takes it away in this time.
  SettleMilliseconds = 5000;

var
  // The program a silent update stopped, until the new one works: brought back if it never does.
  StoppedExe: String;
  // Why it does not.
  Failure: String;
  // Whether that program and its resources are kept, and what Windows said of it.
  Kept: Boolean;
  KeptName, KeptVersion: String;

// The program updates its portable copy, in the folder /DIR names (PORTABLE_INSTALLER_ARGUMENT of ks-updates). With no
// /KEYSWITCHUPDATE=1 beside it, the files are only unpacked there: the program tries a new version so while it works itself.
function IsPortableUpdate: Boolean;
begin
  Result := CompareText(
    ExpandConstant('{param:KEYSWITCHPORTABLE|0}'),
    '1') = 0;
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

procedure KillKeySwitch;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM KeySwitch.exe', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode);
  WaitForKeySwitchToExit(ForcedExitWaitMilliseconds);
end;

// Restart Manager closes only programs that answer the request to end the session;
// KeySwitch lives in the tray and its window only hides, so a running KeySwitch kept
// its files and the installation stopped with exit code 5.
procedure StopKeySwitch(GraceMilliseconds: Integer);
begin
  if not CheckForMutexes(KeySwitchMutex) then
    Exit;
  if not WaitForKeySwitchToExit(GraceMilliseconds) then
    KillKeySwitch;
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

// Copies the files of a folder, and of the folders in it, over those of another.
function CopyFolder(Source, Target: String): Boolean;
var
  Found: TFindRec;
begin
  Result := ForceDirectories(Target);
  if not Result or not FindFirst(Source + '\*', Found) then
    Exit;
  try
    repeat
      if (Found.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0 then
        Result := FileCopy(Source + '\' + Found.Name, Target + '\' + Found.Name, False)
      else if (Found.Name <> '.') and (Found.Name <> '..') then
        Result := CopyFolder(Source + '\' + Found.Name, Target + '\' + Found.Name);
    until not Result or not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

// The folder of the program, with its last backslash, and the one beside it where the previous version is kept.
function ProgramFolder: String;
begin
  Result := ExtractFilePath(StoppedExe);
end;

function KeptFolder: String;
begin
  Result := ProgramFolder + UpdateFolderName;
end;

// Copied and not moved: the old program stays in its place until the new one takes it.
procedure KeepPrevious;
begin
  DelTree(KeptFolder, True, True, True);
  RegQueryStringValue(HKEY_CURRENT_USER, InstalledKey, 'DisplayName', KeptName);
  RegQueryStringValue(HKEY_CURRENT_USER, InstalledKey, 'DisplayVersion', KeptVersion);
  Kept := CopyFolder(ProgramFolder + 'resources', KeptFolder + '\resources') and FileCopy(StoppedExe, KeptFolder + '\KeySwitch.exe', False);
end;

// Nothing is kept where the update gave up before it replaced anything.
function BringPreviousBack: Boolean;
var
  Tries: Integer;
begin
  Result := not Kept;
  if Result then
    Exit;
  if not IsPortableUpdate and (KeptVersion <> '') then
  begin
    RegWriteStringValue(HKEY_CURRENT_USER, InstalledKey, 'DisplayName', KeptName);
    RegWriteStringValue(HKEY_CURRENT_USER, InstalledKey, 'DisplayVersion', KeptVersion);
  end;
  CopyFolder(KeptFolder + '\resources', ProgramFolder + 'resources');
  Tries := 0;
  repeat
    Result := FileCopy(KeptFolder + '\KeySwitch.exe', StoppedExe, False);
    if not Result then
      Sleep(ExeReleasePollMilliseconds);
    Tries := Tries + 1;
  until Result or (Tries >= ExeReleaseTries);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if IsKeySwitchAutoUpdate then
  begin
    StopKeySwitch(UpdateExitGraceMilliseconds);
    StoppedExe := ExpandConstant('{app}\KeySwitch.exe');
    if WaitForFiles then
    begin
      KeepPrevious;
      if not Kept then
        Failure := CustomMessage('PreviousNotKept');
    end
    else
      Failure := CustomMessage('FilesHeld');
    Result := Failure;
  end
  else if not IsPortableUpdate then
    StopKeySwitch(0);
end;

// Whether a program started goes on running: it takes its mutex, and holds it, and its file is there a while later.
function StartsAndStays(Exe: String): Boolean;
var
  ResultCode, Waited: Integer;
begin
  Result := Exec(Exe, '--hidden', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
  if not Result then
  begin
    if Failure = '' then
      Failure := SysErrorMessage(ResultCode);
    Exit;
  end;
  Waited := 0;
  while FileExists(Exe) and not CheckForMutexes(KeySwitchMutex) and (Waited < StartWaitMilliseconds) do
  begin
    Sleep(PollMilliseconds);
    Waited := Waited + PollMilliseconds;
  end;
  Sleep(SettleMilliseconds);
  Result := FileExists(Exe) and CheckForMutexes(KeySwitchMutex);
end;

// The end of an update: the new program works, or DeinitializeSetup brings the previous one back.
procedure StartUpdated;
begin
  if StartsAndStays(StoppedExe) then
  begin
    DelTree(KeptFolder, True, True, True);
    StoppedExe := '';
    Exit;
  end;
  if not FileExists(StoppedExe) then
    Failure := CustomMessage('ProgramGone')
  else if Failure = '' then
    Failure := CustomMessage('DoesNotRun');
  // One that hangs before it takes its mutex holds its file all the same.
  KillKeySwitch;
end;

// The Rust program is one executable and its resources folder, and it carries no library of its own. What a Python release
// (up to 0.66.2) left in the install folder is removed on an update over it, whichever release that was: its runtime and
// libraries by their kind, its own folders by name. Any other folder the person picks keeps its files: they are not ours,
// and so are those beside a portable copy. The settings and data live in %APPDATA% and are not touched. It goes only once
// the new program is in its place: brought back, the old one needs it.
procedure DeletePythonRelease;
var
  Folder: String;
  Found: TFindRec;
begin
  Folder := ExpandConstant('{app}\');
  if IsPortableUpdate or not FindFirst(Folder + 'python3*.dll', Found) then
    Exit;
  FindClose(Found);
  DelTree(Folder + 'keyswitch', True, True, True);
  DelTree(Folder + 'PIL', True, True, True);
  DelTree(Folder + 'licenses', True, True, True);
  DelTree(Folder + '*.dll', False, True, False);
  DelTree(Folder + '*.pyd', False, True, False);
  DelTree(Folder + '*.zip', False, True, False);
  DelTree(Folder + '*.md', False, True, False);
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
    if StoppedExe <> '' then
      StartUpdated;
    if Failure = '' then
    begin
      DeletePythonRelease;
      DeleteReplacedModels;
    end;
  end;
end;

// The files are in their places by then, and Setup calls that a success: a failed update ends as "a fatal error occurred
// during the actual installation process" does.
function GetCustomSetupExitCode: Integer;
begin
  Result := 0;
  if Failure <> '' then
    Result := 4;
end;

// The program quits as soon as it has started the update of its portable copy, and Setup may give up before it prepares anything.
function InitializeSetup: Boolean;
begin
  if IsPortableUpdate and IsKeySwitchAutoUpdate then
    StoppedExe := AddBackslash(ExpandConstant('{param:DIR|}')) + 'KeySwitch.exe';
  Result := True;
end;

// A silent update fails out of sight: the user is told what happened, what works now and what to do.
procedure TellOfFailure(PreviousWorks: Boolean);
var
  Works: String;
  ResultCode: Integer;
begin
  if PreviousWorks then
    Works := CustomMessage('PreviousWorks')
  else
    Works := CustomMessage('PreviousLost');
  if TaskDialogMsgBox(CustomMessage('UpdateFailed'), Failure + #13#10#13#10 + Works + #13#10#13#10 + CustomMessage('WhatToDo'), mbError,
    MB_OKCANCEL, [CustomMessage('OpenRelease'), CustomMessage('CloseMessage')], 0) = IDOK then
    ShellExec('open', 'https://github.com/olegius88/keyswitch/releases/tag/v{#MyAppVersion}', '', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
end;

// An update that did not come to its end left the user without KeySwitch, with no word of it.
procedure DeinitializeSetup;
var
  Works: Boolean;
begin
  if StoppedExe = '' then
    Exit;
  if Failure = '' then
    Failure := CustomMessage('NotFinished');
  // One that is still quitting would take the new start for a second one; one that goes on needs none.
  Works := not WaitForKeySwitchToExit(UpdateExitGraceMilliseconds) or (BringPreviousBack and StartsAndStays(StoppedExe));
  if Works then
    DelTree(KeptFolder, True, True, True);
  TellOfFailure(Works);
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
