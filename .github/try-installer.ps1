# Installs the Windows test build as a person would, opens it from where it was
# installed, installs it again over itself, and uninstalls it.
param([Parameter(Mandatory)] [string] $Installer)
$ErrorActionPreference = 'Stop'

function Install {
    $setup = Start-Process -FilePath $Installer -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/LOG=install.log' -Wait -PassThru
    if ($setup.ExitCode -ne 0) {
        Get-Content install.log
        throw "The installer stopped with code $($setup.ExitCode)"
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
    $null = '' | & $reader mus 2>&1
    if ($LASTEXITCODE -lt 0) { throw "The Finale reader does not start: $LASTEXITCODE" }
}

$name = $shortcuts[0].BaseName -replace ' Test$', ''
& "$PSScriptRoot/open-window.ps1" -Program $program -Title $name -Screenshot installed.png

Install
if (-not (Test-Path $program)) { throw 'Installing again lost the program' }
Start-Process -FilePath "$folder/unins000.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES' -Wait
# The uninstaller finishes from a copy of itself.
$deadline = (Get-Date).AddSeconds(30)
while ((Test-Path $folder) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
if (Test-Path $folder) { throw "Uninstalling left $folder" }

# The reader's exit code, without input, would otherwise be the script's.
exit 0
