# Opens the interface proof and uses it through UI Automation, which is what
# Narrator and other Windows screen readers read. Then types accented letters
# on a French keyboard, switches keyboards, and opens and saves a score.
param(
    [Parameter(Mandatory)] [string] $Program,
    [Parameter(Mandatory)] [string] $Title
)
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Melodia -Name Keyboard -MemberDefinition @'
[DllImport("user32.dll")]
public static extern bool SetForegroundWindow(System.IntPtr window);
[DllImport("user32.dll")]
public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")]
public static extern System.IntPtr GetKeyboardLayout(uint thread);
[DllImport("user32.dll")]
public static extern uint MapVirtualKeyEx(uint code, uint type, System.IntPtr layout);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern System.IntPtr SendMessage(System.IntPtr window, uint message, System.IntPtr w, string text);
[DllImport("user32.dll")]
public static extern bool PostMessage(System.IntPtr window, uint message, System.IntPtr w, System.IntPtr l);
'@

$automation = [System.Windows.Automation.AutomationElement]
$scope = [System.Windows.Automation.TreeScope]::Descendants

function Show-All($Element) {
    Write-Host "In $($Element.Current.ControlType.ProgrammaticName) '$($Element.Current.Name)':"
    $all = [System.Windows.Automation.Condition]::TrueCondition
    $Element.FindAll($scope, $all) | Select-Object -First 100 | ForEach-Object {
        Write-Host "  $($_.Current.ControlType.ProgrammaticName) $($_.Current.ClassName) $($_.Current.AutomationId) '$($_.Current.Name)'"
    }
}

# Finds a control by its name, waiting for it to appear.
function Find-Control([string] $Name, [string] $Type = 'Button') {
    $condition = [System.Windows.Automation.AndCondition]::new(
        [System.Windows.Automation.PropertyCondition]::new($automation::NameProperty, $Name),
        [System.Windows.Automation.PropertyCondition]::new(
            $automation::ControlTypeProperty, [System.Windows.Automation.ControlType]::$Type))
    foreach ($try in 1..40) {
        $found = $window.FindFirst($scope, $condition)
        if ($found) { return $found }
        Start-Sleep -Milliseconds 250
    }
    Show-All $window
    throw "No $Type called '$Name'"
}

# Waits until no control has a name any more.
function Wait-Gone([string] $Name) {
    $condition = [System.Windows.Automation.PropertyCondition]::new($automation::NameProperty, $Name)
    foreach ($try in 1..40) {
        if (-not $window.FindFirst($scope, $condition)) { return }
        Start-Sleep -Milliseconds 250
    }
    Show-All $window
    throw "'$Name' is still there"
}

# Waits for one of Windows' own dialogs in front of Melodia. The first one can
# take long on a busy machine.
function Find-Dialog([string] $Keys) {
    $condition = [System.Windows.Automation.PropertyCondition]::new($automation::ClassNameProperty, '#32770')
    foreach ($try in 1..120) {
        $found = $window.FindFirst($scope, $condition)
        if ($found) { return $found }
        Start-Sleep -Milliseconds 250
    }
    Show-All $window
    throw "$Keys opens no dialog"
}

# Waits until the window has the name of a file.
function Wait-Title([string] $File) {
    foreach ($try in 1..40) {
        $melodia.Refresh()
        if ($melodia.MainWindowTitle -eq "$File - $Title") { return }
        Start-Sleep -Milliseconds 250
    }
    Show-All $window
    throw "The window should be named after $File, not '$($melodia.MainWindowTitle)'"
}

# Finds a part of one of Windows' own dialogs by its number and class.
function Find-Part($Dialog, [string] $Number, [string] $Class) {
    $condition = [System.Windows.Automation.AndCondition]::new(
        [System.Windows.Automation.PropertyCondition]::new($automation::AutomationIdProperty, $Number),
        [System.Windows.Automation.PropertyCondition]::new($automation::ClassNameProperty, $Class))
    foreach ($try in 1..40) {
        $found = $Dialog.FindFirst($scope, $condition)
        if ($found) { return [IntPtr] $found.Current.NativeWindowHandle }
        Start-Sleep -Milliseconds 250
    }
    Show-All $Dialog
    throw "The dialog has no $Class $Number"
}

function Get-Text($Field) {
    $Field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
}

# The keyboard that Melodia types with.
function Get-Layout {
    $process = [uint32] 0
    $thread = [Melodia.Keyboard]::GetWindowThreadProcessId($melodia.MainWindowHandle, [ref] $process)
    [Melodia.Keyboard]::GetKeyboardLayout($thread)
}

# Presses keys by their code, as a keyboard does. A key's place depends on the
# keyboard: A and Q swap places on a French one.
function Send-Key([byte[]] $Codes) {
    $layout = Get-Layout
    foreach ($flags in 0, 2) {
        foreach ($code in $Codes) {
            $scan = [Melodia.Keyboard]::MapVirtualKeyEx($code, 0, $layout)
            [Melodia.Keyboard]::keybd_event($code, $scan, $flags, [UIntPtr]::Zero)
        }
        [array]::Reverse($Codes)
    }
    Start-Sleep -Milliseconds 200
}

# A French PC: programs start with its keyboard.
Set-WinUserLanguageList -LanguageList 'fr-FR', 'en-US' -Force
$env:RUST_BACKTRACE = '1'
$melodia = Start-Process -FilePath $Program -ArgumentList '--interface-proof' -PassThru -RedirectStandardError melodia.log
try {
    $deadline = (Get-Date).AddSeconds(60)
    while ($melodia.MainWindowTitle -ne $Title) {
        if ($melodia.HasExited) { throw "Melodia stopped with code $($melodia.ExitCode)" }
        if ((Get-Date) -gt $deadline) { throw "No $Title window after 60 seconds" }
        Start-Sleep -Milliseconds 500
        $melodia.Refresh()
    }
    $window = $automation::FromHandle($melodia.MainWindowHandle)

    # A palette button says its name and whether it is on, and can be pressed.
    $staff = Find-Control 'Staff'
    $toggle = $staff.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    if ($toggle.Current.ToggleState -ne 'Off') { throw 'The Staff tool starts switched on' }
    $toggle.Toggle()
    Start-Sleep -Seconds 1
    if ($toggle.Current.ToggleState -ne 'On') { throw 'The Staff tool did not switch on' }
    Write-Host 'A tool can be found, read and picked'

    # Ctrl+Alt+A opens Document Options.
    [void] [Melodia.Keyboard]::SetForegroundWindow($melodia.MainWindowHandle)
    Start-Sleep -Seconds 1
    Send-Key 0x11, 0x12, 0x41
    $fonts = Find-Control 'Fonts'
    $fonts.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    $field = Find-Control 'Lyrics: font' 'Edit'
    Write-Host "The dialog opens, and its fields have names and values: '$(Get-Text $field)'"

    # é has its own key on a French keyboard. ê needs the dead key ^ first.
    $field.SetFocus()
    Start-Sleep -Seconds 1
    Send-Key 0x11, 0x41
    Send-Key 0x32
    Send-Key 0xDD
    Send-Key 0x45
    Start-Sleep -Seconds 1
    $typed = Get-Text $field
    if ($typed -cne "$([char] 0xE9)$([char] 0xEA)") { throw "Typed é and ê, but the field has '$typed'" }
    Write-Host 'Accented letters arrive'

    # Windows+Space switches keyboards while Melodia is open.
    $before = Get-Layout
    Send-Key 0x5B, 0x20
    Start-Sleep -Seconds 2
    if ((Get-Layout) -eq $before) { throw 'Windows+Space did not switch to another keyboard' }
    Send-Key 0x42
    Start-Sleep -Seconds 1
    if ((Get-Text $field) -cne "${typed}b") { throw "Typed b after '$typed', but the field has '$(Get-Text $field)'" }
    Write-Host 'Typing goes on after switching keyboards'

    # Escape closes Document Options, Ctrl+O opens Windows' own dialog.
    $score = Join-Path $env:RUNNER_TEMP 'Été.musicxml'
    Set-Content -Path $score -Encoding utf8 -Value @'
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions></attributes>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><type>whole</type></note></measure></part></score-partwise>
'@
    Send-Key 0x1B
    Wait-Gone 'Lyrics: font'
    Send-Key 0x11, 0x4F
    $open = Find-Dialog 'Ctrl+O'
    Start-Sleep -Seconds 1
    # UI Automation shows the old parts of this dialog without their patterns,
    # so they get plain window messages. Their numbers are the same in every
    # language: 1148 is the field for the name, or 1001 when saving, and 1 is the
    # button.
    $field = Find-Part $open '1148' 'Edit'
    [void] [Melodia.Keyboard]::SendMessage($field, 0x0C, [IntPtr]::Zero, $score)
    [void] [Melodia.Keyboard]::PostMessage((Find-Part $open '1' 'Button'), 0xF5, [IntPtr]::Zero, [IntPtr]::Zero)
    Wait-Title 'Été.musicxml'
    Write-Host 'A score opens from the dialog'

    # Ctrl+S asks where, because the score came from another kind of file.
    $saved = Join-Path $env:RUNNER_TEMP 'Été.melodia'
    Send-Key 0x11, 0x53
    $save = Find-Dialog 'Ctrl+S'
    Start-Sleep -Seconds 1
    [void] [Melodia.Keyboard]::SendMessage((Find-Part $save '1001' 'Edit'), 0x0C, [IntPtr]::Zero, $saved)
    [void] [Melodia.Keyboard]::PostMessage((Find-Part $save '1' 'Button'), 0xF5, [IntPtr]::Zero, [IntPtr]::Zero)
    Wait-Title 'Été.melodia'
    $first = (Get-Item $saved).LastWriteTimeUtc
    # From then on it replaces the file without asking.
    Start-Sleep -Seconds 1
    Send-Key 0x11, 0x53
    foreach ($try in 1..40) {
        if ((Get-Item $saved).LastWriteTimeUtc -gt $first) { break }
        Start-Sleep -Milliseconds 250
    }
    if ((Get-Item $saved).LastWriteTimeUtc -le $first) { throw 'Ctrl+S did not save again' }
    Write-Host 'A score is saved, and saved again'
} finally {
    $melodia.Refresh()
    if ($melodia.HasExited) { Write-Host "Melodia stopped with code $($melodia.ExitCode)" }
    elseif (-not $melodia.Responding) { Write-Host 'Melodia hangs' }
    Get-Content melodia.log | Write-Host
    if (-not $melodia.HasExited) { $melodia.Kill() }
}
