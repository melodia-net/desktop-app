# Starts Melodia, waits for its window, takes a screenshot and closes it.
param(
    [Parameter(Mandatory)] [string] $Program,
    [Parameter(Mandatory)] [string] $Screenshot
)
$ErrorActionPreference = 'Stop'

$melodia = Start-Process -FilePath $Program -PassThru
$deadline = (Get-Date).AddSeconds(60)
while ($melodia.MainWindowTitle -ne 'Melodia') {
    if ($melodia.HasExited) { throw "Melodia stopped with code $($melodia.ExitCode)" }
    if ((Get-Date) -gt $deadline) { throw 'No Melodia window after 60 seconds' }
    Start-Sleep -Milliseconds 500
    $melodia.Refresh()
}
# The window appears before its first frame.
Start-Sleep -Seconds 5

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
[System.Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$image.Save([System.IO.Path]::Combine($PWD, $Screenshot))

if ($melodia.HasExited) { throw "Melodia stopped with code $($melodia.ExitCode)" }
$null = $melodia.CloseMainWindow()
if (-not $melodia.WaitForExit(10000)) { throw 'Melodia did not close' }
if ($melodia.ExitCode -ne 0) { throw "Melodia closed with code $($melodia.ExitCode)" }
