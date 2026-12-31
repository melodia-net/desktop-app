# Opens the interface proof and uses it through UI Automation, which is what
# Narrator and other Windows screen readers read. Then types accented letters
# on a French keyboard.
param(
    [Parameter(Mandatory)] [string] $Program,
    [Parameter(Mandatory)] [string] $Title
)
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type -Namespace Melodia -Name Keyboard -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern System.IntPtr LoadKeyboardLayout(string layout, uint flags);
[DllImport("user32.dll")]
public static extern bool PostMessage(System.IntPtr window, uint message, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")]
public static extern bool SetForegroundWindow(System.IntPtr window);
[DllImport("user32.dll")]
public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")]
public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
[DllImport("user32.dll")]
public static extern System.IntPtr GetKeyboardLayout(uint thread);
[DllImport("user32.dll")]
public static extern uint MapVirtualKey(uint code, uint type);
'@

$automation = [System.Windows.Automation.AutomationElement]
$scope = [System.Windows.Automation.TreeScope]::Descendants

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
    Write-Host 'What there is:'
    $all = [System.Windows.Automation.Condition]::TrueCondition
    $window.FindAll($scope, $all) | ForEach-Object {
        Write-Host "  $($_.Current.ControlType.ProgrammaticName) '$($_.Current.Name)'"
    }
    throw "No $Type called '$Name'"
}

function Get-Text($Field) {
    $Field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
}

# Presses keys by their code, as a keyboard does.
function Send-Key([byte[]] $Codes) {
    foreach ($flags in 0, 2) {
        foreach ($code in $Codes) {
            $scan = [Melodia.Keyboard]::MapVirtualKey($code, 0)
            [Melodia.Keyboard]::keybd_event($code, $scan, $flags, [UIntPtr]::Zero)
        }
        [array]::Reverse($Codes)
    }
    Start-Sleep -Milliseconds 200
}

$melodia = Start-Process -FilePath $Program -ArgumentList '--interface-proof' -PassThru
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

    # Plain letters first, so that a failure says which part is at fault.
    $field.SetFocus()
    Start-Sleep -Seconds 1
    Write-Host "Focus is on '$($automation::FocusedElement.Current.Name)'"
    Send-Key 0x11, 0x41
    Send-Key 0x42
    Start-Sleep -Seconds 1
    if ((Get-Text $field) -cne 'b') { throw "Typed b, but the field has '$(Get-Text $field)'" }

    # é has its own key on a French keyboard. ê needs the dead key ^ first.
    $french = [Melodia.Keyboard]::LoadKeyboardLayout('0000040C', 1)
    [void] [Melodia.Keyboard]::PostMessage($melodia.MainWindowHandle, 0x50, [IntPtr]::Zero, $french)
    Start-Sleep -Seconds 1
    $process = [uint32] 0
    $thread = [Melodia.Keyboard]::GetWindowThreadProcessId($melodia.MainWindowHandle, [ref] $process)
    Write-Host ('Keyboard {0:X}, wanted {1:X}' -f [int64] [Melodia.Keyboard]::GetKeyboardLayout($thread), [int64] $french)
    Write-Host "In front: $([Melodia.Keyboard]::GetForegroundWindow()), Melodia: $($melodia.MainWindowHandle)"
    Write-Host "Focus is on '$($automation::FocusedElement.Current.Name)'"
    Send-Key 0x42
    Start-Sleep -Seconds 1
    Write-Host "After another b: '$(Get-Text $field)'"
    Send-Key 0x11, 0x41
    Send-Key 0x32
    Start-Sleep -Seconds 1
    Write-Host "After é: '$(Get-Text $field)'"
    Send-Key 0xDD
    Send-Key 0x45
    Start-Sleep -Seconds 1
    $typed = Get-Text $field
    if ($typed -cne "$([char] 0xE9)$([char] 0xEA)") { throw "Typed é and ê, but the field has '$typed'" }
    Write-Host 'Accented letters arrive'
} finally {
    if (-not $melodia.HasExited) { $melodia.Kill() }
}
