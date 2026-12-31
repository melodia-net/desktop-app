# Starts Melodia, checks that the white page appears, saves a screenshot and
# closes it.
param(
    [Parameter(Mandatory)] [string] $Program,
    [Parameter(Mandatory)] [string] $Title,
    [Parameter(Mandatory)] [string] $Screenshot
)
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)

# Copies the screen to $image and returns the percentage of it that is white.
function Get-WhiteShare {
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $white = 0
    $total = 0
    for ($x = 0; $x -lt $screen.Width; $x += 8) {
        for ($y = 0; $y -lt $screen.Height; $y += 8) {
            $total++
            if ($image.GetPixel($x, $y).ToArgb() -eq -1) { $white++ }
        }
    }
    100 * $white / $total
}

$before = Get-WhiteShare
$melodia = Start-Process -FilePath $Program -PassThru
$deadline = (Get-Date).AddSeconds(60)
while ($melodia.MainWindowTitle -ne $Title) {
    if ($melodia.HasExited) { throw "Melodia stopped with code $($melodia.ExitCode)" }
    if ((Get-Date) -gt $deadline) { throw "No $Title window after 60 seconds" }
    Start-Sleep -Milliseconds 500
    $melodia.Refresh()
}
# The window appears before its first frame.
Start-Sleep -Seconds 5

$after = Get-WhiteShare
$image.Save([System.IO.Path]::Combine($PWD, $Screenshot))
Write-Host "White: $before% before, $after% after"
if ($after - $before -lt 15) { throw 'The page did not appear' }

if ($melodia.HasExited) { throw "Melodia stopped with code $($melodia.ExitCode)" }
$null = $melodia.CloseMainWindow()
if (-not $melodia.WaitForExit(10000)) { throw 'Melodia did not close' }
if ($melodia.ExitCode -ne 0) { throw "Melodia closed with code $($melodia.ExitCode)" }
