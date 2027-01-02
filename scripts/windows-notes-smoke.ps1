# Run with Windows PowerShell -STA and a disposable blank Notepad foreground.
param([Parameter(Mandatory)][string]$Layout,[Parameter(Mandatory)][switch]$DisposableNotepad)
$ErrorActionPreference = 'Stop'
if (!$DisposableNotepad -or [Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') {
    throw 'Use Windows PowerShell -STA and select a disposable blank Notepad window.'
}
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase,UIAutomationClient,UIAutomationTypes
$assembly = [Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$desktop = $assembly.GetType('Flow.DesktopWindow',$true)
$notes = $assembly.GetType('Flow.NoteActions',$true)
$static = [Reflection.BindingFlags]'Static,NonPublic'
$instance = [Reflection.BindingFlags]'Instance,NonPublic'
$foreground = $desktop.GetMethod('GetForegroundWindow',$static)
$hwnd = $foreground.Invoke($null,@())
$root = [Windows.Automation.AutomationElement]::FromHandle($hwnd)
if ((Get-Process -Id $root.Current.ProcessId).ProcessName -ne 'Notepad') { throw 'Notepad must be foreground.' }
$target = [Activator]::CreateInstance($desktop,$instance,$null,@($hwnd,1),$null)
$app = [Windows.Application]::new()
$active = [Func[bool]]{ $true }
$never = [Func[bool]]{ $false }
$observe = $notes.GetMethod('Observe',$static)
$empty = $notes.GetMethod('Empty',$static)
$point = $notes.GetMethod('Point',$static)
$click = $notes.GetMethod('Click',$instance)
function Read-Tabs {
    param([bool]$VerifyBlank)
    $snapshot = $observe.Invoke($null,@($target,$active,$true,$false,$VerifyBlank))
    if ($VerifyBlank) {
        $editor = $snapshot.GetType().GetField('Editor',$instance).GetValue($snapshot)
        if (!$empty.Invoke($null,@($editor))) { throw 'The disposable editor must be blank.' }
    }
    $snapshot.GetType().GetField('Tabs',$instance).GetValue($snapshot).Length
}
function Expect-Refusal {
    param([object]$Reference,[Func[bool]]$Guard)
    try { $null = $click.Invoke($Reference,@($Guard)) }
    catch {
        $errorCause=$_.Exception.GetBaseException()
        if ($errorCause -is [InvalidOperationException] -and $errorCause.Message -match '^Notepad is no longer the current window\.|^The marked Notepad control changed\.') { return }
        throw
    }
    throw 'The stale or cancelled reference was used.'
}
try {
    if ((Read-Tabs $false) -ne 1) { throw 'Use a disposable Notepad window with one blank tab.' }
    $null = Read-Tabs $true
    $reference = $point.Invoke($null,@($target,$active))
    try {
        if ((Read-Tabs $false) -ne 1 -or $foreground.Invoke($null,@()) -ne $hwnd) {
            throw 'Point changed the tabs or foreground window.'
        }
        Expect-Refusal $reference $never
    } finally { $reference.Dispose() }
    if ((Read-Tabs $false) -ne 1) { throw 'Cancellation created a tab.' }
    $reference = $point.Invoke($null,@($target,$active))
    try {
        $result = $click.Invoke($reference,@($active))
        if ($result -ne 'I created a blank tab in Notepad.' -or (Read-Tabs $true) -ne 2) {
            throw 'Click did not produce exactly one new blank tab.'
        }
        Expect-Refusal $reference $active
        if ((Read-Tabs $false) -ne 2) { throw 'Repeated click created another tab.' }
    } finally { $reference.Dispose() }
    'PASS Notepad pointing preserves focus, cancellation leaves tabs unchanged, and click creates one blank tab'
} finally {
    $target.Dispose()
    $app.Shutdown()
}
