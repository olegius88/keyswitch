# Updates the installed copy, which runs, as the program does, and takes the new KeySwitch.exe away once it is in its place, as an
# antivirus that suspects it does (.github/workflows/ci.yml). The version that was there has to be back, whole and working, and the
# user told of it.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = "Stop"
$root = "$env:LOCALAPPDATA\Programs\KeySwitch"
$app = Join-Path $root "KeySwitch.exe"

function Get-Installed {
    # The files of the copy, and what Windows says is installed.
    $entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{8E630D23-C19A-4B31-9D59-0F75F925BB95}_is1"
    return (@((Get-ItemProperty -LiteralPath $entry).DisplayVersion) + (Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { "$($_.FullName) $((Get-FileHash -LiteralPath $_.FullName).Hash)" })) -join "`n"
}

function Wait-For([int]$Seconds, [string]$What, [scriptblock]$Found) {
    for ($deadline = (Get-Date).AddSeconds($Seconds); (Get-Date) -lt $deadline; Start-Sleep -Milliseconds 200) {
        $result = & $Found
        if ($result) { return $result }
    }
    throw "$What did not come in $Seconds seconds"
}

$before = Get-Installed
# Tried beside the program first, as a version from 0.96.5 on does before it quits: the files are unpacked, and the program goes on.
$old = Get-Process -Name "KeySwitch" | Select-Object -First 1
$trial = Join-Path $root "KeySwitch-update"
$unpacking = Start-Process -FilePath $Setup -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/KEYSWITCHPORTABLE=1", "/DIR=$trial" -PassThru
$null = $unpacking.Handle
if (-not $unpacking.WaitForExit(120000) -or $unpacking.ExitCode -ne 0) { throw "the new version was not unpacked beside the old one" }
$check = Start-Process -FilePath (Join-Path $trial "KeySwitch.exe") -ArgumentList "--self-check" -PassThru
$null = $check.Handle
if (-not $check.WaitForExit(60000) -or $check.ExitCode -ne 0) { throw "the new version does not start" }
if ($old.HasExited) { throw "the trial of the new version stopped the old one" }
Remove-Item -LiteralPath $trial -Recurse -Force
if ((Get-Installed) -ne $before) { throw "the trial of the new version changed the installed one" }

$watcher = New-Object System.IO.FileSystemWatcher $root
$update = Start-Process -FilePath $Setup -ArgumentList "/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/NORESTARTAPPLICATIONS", "/KEYSWITCHUPDATE=1" -PassThru
$null = $update.Handle
# Inno Setup writes a file under a name of its own and renames it.
do {
    $change = $watcher.WaitForChanged([System.IO.WatcherChangeTypes]::Renamed, 120000)
    if ($change.TimedOut) { throw "the update put no new program in its place" }
} until ($change.Name -eq "KeySwitch.exe")
Wait-For 20 "the end of the new program" {
    Get-Process -Name "KeySwitch" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $app -Force -ErrorAction SilentlyContinue
    -not (Test-Path -LiteralPath $app)
} | Out-Null

$message = Wait-For 120 "the message to the user" {
    Get-Process | Where-Object { $_.Name -like "KeySwitch-Setup-*" -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
}
"the installer says: $($message.MainWindowTitle)"
$back = Get-Process -Name "KeySwitch" -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $app }
if (-not $back) { throw "the previous version does not run" }
if (-not $message.CloseMainWindow()) { throw "the message cannot be closed" }
if (-not $update.WaitForExit(30000)) { $update.Kill(); throw "the installer goes on after its message" }
if ($update.ExitCode -eq 0) { throw "the failed update says it is done" }
if (Test-Path -LiteralPath $trial) { throw "the installer left what it kept" }
# The new version may leave files of its own beside the old ones, and the uninstaller, which knows both, is the new one.
$lost = Compare-Object ($before -split "`n") ((Get-Installed) -split "`n") | Where-Object { $_.SideIndicator -eq "<=" -and $_.InputObject -notmatch '\\unins\d+\.(exe|dat) ' }
if ($lost) { throw "the previous version is not what it was:`n$($lost.InputObject -join "`n")" }
"the previous version is back and runs"
