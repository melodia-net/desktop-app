# Installs the Windows test build as a person would, opens it from where it was
# installed, installs it again over itself, and uninstalls it.
param([Parameter(Mandatory)] [string] $Installer)
$ErrorActionPreference = 'Stop'

# Runs a program to its end and returns its exit code. One that hangs would
# otherwise hold the machine for six hours and say nothing.
function Run($Program, $Options, $Seconds = 120) {
    Write-Host "$(Get-Date -Format HH:mm:ss) $Program $($Options.ArgumentList)"
    $process = Start-Process -FilePath $Program @Options -PassThru
    # Without this, the exit code is lost when the program ends.
    $null = $process.Handle
    if (-not $process.WaitForExit($Seconds * 1000)) {
        Get-Process | Where-Object MainWindowTitle | Format-Table Name, Id, MainWindowTitle | Out-String | Write-Host
        if (Test-Path install.log) { Get-Content install.log -Tail 30 | Write-Host }
        $process.Kill($true)
        throw "$Program still ran after $Seconds seconds"
    }
    $process.ExitCode
}

function Install {
    $code = Run $Installer @{ ArgumentList = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/LOG=install.log' }
    if ($code -ne 0) {
        Get-Content install.log
        throw "The installer stopped with code $code"
    }
}

Install
$shortcuts = @(Get-ChildItem ([Environment]::GetFolderPath('Programs')), ([Environment]::GetFolderPath('Desktop')) -Filter '* Test.lnk')
if ($shortcuts.Count -ne 2) { throw "Expected 2 shortcuts, found: $shortcuts" }
$program = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcuts[0].FullName).TargetPath
$folder = Split-Path $program
Get-ChildItem -Recurse -File $folder | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.FullName }

# Without input the Finale reader has nothing to read, but it must start.
$reader = "$folder/melodia-finale-reader.exe"
if (Test-Path $reader) {
    $null = New-Item -Force empty
    $code = Run $reader @{ ArgumentList = 'mus'; RedirectStandardInput = 'empty'; RedirectStandardOutput = 'reader.out'; RedirectStandardError = 'reader.err' } 30
    Get-Content reader.err
    if ($code -ne 1) { throw "The Finale reader stopped with code $code instead of 1" }
}

$name = $shortcuts[0].BaseName -replace ' Test$', ''
& "$PSScriptRoot/open-window.ps1" -Program $program -Title $name -Screenshot installed.png

Install
if (-not (Test-Path $program)) { throw 'Installing again lost the program' }
$null = Run "$folder/unins000.exe" @{ ArgumentList = '/VERYSILENT', '/SUPPRESSMSGBOXES' }
# The uninstaller finishes from a copy of itself.
$deadline = (Get-Date).AddSeconds(30)
while ((Test-Path $folder) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
if (Test-Path $folder) { throw "Uninstalling left $folder" }
