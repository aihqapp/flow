# Run inside windows-desktop-smoke.ps1 after the local OCR exercise.
param([Parameter(Mandatory)][Diagnostics.Process]$Board)
$ErrorActionPreference='Stop'
if (!(Test-Path -LiteralPath "$qa\tools\codex.exe")) {throw 'Missing visual fixture'}
$requests = "$qa\tools\requests"
foreach ($case in 'discard','share','pause') {
    Focus-Fixture $p
    Set-Field 'Computer instruction' "Explain this board $case"
    Press-Control 'Ask about image'
    Approve-Step 'Capture preview' $Board
    Wait-Until { (Find-Control 'Share with Codex').Current.IsEnabled } 'image preview'
    Focus-Fixture $p
    if (!(Read-Result).Contains("Explain this board $case")) { throw 'Unreviewed prompt' }
    if ($case -eq 'discard') {
        Press-Control Discard
        Wait-Until {Find-Control Discarded} 'discard'
        if (Test-Path -LiteralPath $requests) {throw 'Provider contacted before consent'}
        continue
    }
    Press-Control 'Share with Codex'
    if ($case -eq 'share') {
        Wait-Until { (Read-Result) -eq 'Wide board with dark marks above.' } 'image reply'
        if ([IO.File]::ReadAllText($requests) -ne 'x') {throw 'Unexpected provider requests'}
    } else {
        Wait-Until { [IO.File]::ReadAllText($requests) -eq 'xx' } 'second provider request'
        Press-Control Stop
        Wait-Until { Find-Control Stopped } 'stop image request'
        Wait-Until { !(Get-Process codex -ErrorAction Ignore | Where-Object Path -eq "$qa\tools\codex.exe") } 'provider exit'
        if (Read-Result) {throw 'Retained visual reply'}
        Select-Fixture $Board 1
    }
}
'PASS visual preview, discard, isolated image request, reply and cancellation'
