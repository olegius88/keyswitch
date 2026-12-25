# Updates a portable copy with the installer as the program does, and checks what is left (.github/workflows/ci.yml).
# -Setup and -Archive are the files of this build; -Folder is where the copy stands, and is made: a folder, or the root of a drive.
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Folder
)
$ErrorActionPreference = "Stop"

function Get-Outside {
    # What an installed copy leaves outside its folder: its entry among the installed programs and its shortcut.
    $registry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{8E630D23-C19A-4B31-9D59-0F75F925BB95}_is1"
    $menu = Join-Path ([Environment]::GetFolderPath("Programs")) "KeySwitch\KeySwitch.lnk"
    $entry = if (Test-Path -LiteralPath $registry) { (Get-ItemProperty -LiteralPath $registry).InstallLocation } else { "no entry" }
    $target = if (Test-Path -LiteralPath $menu) { (New-Object -ComObject WScript.Shell).CreateShortcut($menu).TargetPath } else { "no shortcut" }
    return "$entry|$target"
}

function Wait-Exit($Process, [int]$Milliseconds, [string]$What) {
    $null = $Process.Handle
    if (-not $Process.WaitForExit($Milliseconds)) { $Process.Kill(); throw "$What did not finish in $Milliseconds ms" }
}

Expand-Archive -LiteralPath $Archive -DestinationPath $Folder -Force
$exe = Join-Path $Folder "KeySwitch.exe"
$new = (Get-FileHash -LiteralPath $exe).Hash
$before = Get-Outside
Wait-Exit (Start-Process -FilePath $exe -ArgumentList "--diagnose" -RedirectStandardOutput (Join-Path ([IO.Path]::GetTempPath()) "portable-first.json") -PassThru) 60000 "the portable program's --diagnose"
# The settings and what else lies in the folder are the user's; the program and one of its tables are of another version. A Python
# runtime beside them is no old release of ours here.
$mine = @{ "config\mark.txt" = "kept"; "python312.dll" = "mine"; "archive.zip" = "mine"; "notes.md" = "mine" }
foreach ($name in $mine.Keys) { Set-Content -LiteralPath (Join-Path $Folder $name) -Value $mine[$name] }
Set-Content -LiteralPath $exe -Value "old"
Set-Content -LiteralPath (Join-Path $Folder "resources\identifiers.kst") -Value "old"
$directory = if ($Folder.Contains(" ")) { "`"/DIR=$Folder`"" } else { "/DIR=$Folder" }
$update = Start-Process -FilePath $Setup -ArgumentList "/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/NORESTARTAPPLICATIONS", "/KEYSWITCHUPDATE=1", "/KEYSWITCHPORTABLE=1", $directory -PassThru
Wait-Exit $update 300000 "the update"
if ($update.ExitCode -ne 0) { throw "the update exited with $($update.ExitCode)" }
# The drive of `subst` is a folder to the system, which may name the running program by either.
$started = $null
for ($attempt = 0; $attempt -lt 120 -and -not $started; $attempt++) {
    Start-Sleep -Milliseconds 250
    $started = Get-Process -Name "KeySwitch" -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $started) { throw "the update did not start the portable copy" }
"started: $($started.Path)"
$started | Stop-Process -Force
$started.WaitForExit()
if ((Get-FileHash -LiteralPath $exe).Hash -ne $new) { throw "the program was not replaced" }
if ((Get-Item -LiteralPath (Join-Path $Folder "resources\identifiers.kst")).Length -lt 1000) { throw "the resources were not replaced" }
foreach ($name in $mine.Keys) {
    $path = Join-Path $Folder $name
    if (-not (Test-Path -LiteralPath $path) -or (Get-Content -LiteralPath $path) -ne $mine[$name]) { throw "the update took $name of the user" }
}
$left = Get-ChildItem -LiteralPath $Folder -Name
"after the update: $($left -join ', ')"
$foreign = $left | Where-Object { $_ -notin @("KeySwitch.exe", "resources", "portable.txt", "config", "data") -and $_ -notin $mine.Keys }
if ($foreign) { throw "the update left in the folder: $($foreign -join ', ')" }
$after = Get-Outside
if ($after -ne $before) { throw "the update changed what is outside the folder: $before became $after" }
