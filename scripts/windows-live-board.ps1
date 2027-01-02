# Run from the opt-in Windows desktop smoke with an empty window selection.
param(
    [Parameter(Mandatory)][Diagnostics.Process]$Board,
    [Parameter(Mandatory)][Diagnostics.Process]$Destination
)
$ErrorActionPreference = 'Stop'
$dot = [char]0x00b7
$dash = [char]0x2014
$boardDescription = "2 $dot FixtureBoard $dash Flow desktop Board"
$messageLog = Join-Path $qa 'Message.txt'

function Assert-BoardFixture {
    $Board.Refresh()
    if ($Board.HasExited -or $Board.MainWindowHandle -eq 0 -or
        $Board.ProcessName -cne 'FixtureBoard' -or
        $Board.MainModule.FileName -ne (Join-Path $qa 'FixtureBoard.exe') -or
        $Board.MainWindowTitle -cne 'Flow desktop Board') {
        throw 'Expected the generated board process and window'
    }
    $root = [Windows.Automation.AutomationElement]::FromHandle($Board.MainWindowHandle)
    $controls = $root.FindAll([Windows.Automation.TreeScope]::Descendants,
        [Windows.Automation.Automation]::ControlViewCondition)
    # The non-client title bar can also appear in UI Automation.
    $clientControls = @($controls | Where-Object {
        $_.Current.ControlType -ne [Windows.Automation.ControlType]::TitleBar -and
        $_.Current.NativeWindowHandle -ne 0
    })
    if ($root.Current.ProcessId -ne $Board.Id -or
        $clientControls.Count -ne 1 -or
        $clientControls[0].Current.Name -cne 'Next' -or
        ($clientControls[0].Current.ControlType -notin @([Windows.Automation.ControlType]::Button,[Windows.Automation.ControlType]::Pane)) -or
        $clientControls[0].Current.ClassName -notmatch '^WindowsForms10\.BUTTON\.' -or
        $clientControls[0].Current.ProcessId -ne $Board.Id) {
        throw 'Unexpected board controls'
    }
}

$Destination.Refresh()
$destinationTitle = $Destination.MainWindowTitle
if ($Destination.HasExited -or $Destination.MainWindowHandle -eq 0 -or
    $Destination.ProcessName -cne 'FixtureMessage' -or
    $Destination.MainModule.FileName -ne (Join-Path $qa 'FixtureMessage.exe') -or
    $destinationTitle -cnotin @('Flow desktop Message', 'Flow WPF destination') -or
    [IO.File]::ReadAllText($messageLog) -cne 'Unchanged') {
    throw 'Expected the generated destination with its original message'
}
$destinationDescription = "1 $dot FixtureMessage $dash $destinationTitle"
Assert-BoardFixture
Select-Fixture $Destination 1
Select-Fixture $Board 2

# Check the entire locally recognized client area before allowing image sharing.
Focus-Fixture $p
Press-Control 'Read window'
Approve-Step 'Switch and inspect' $Board
Wait-Until { Find-Control 'Local inspection' } 'disposable board inspection'
$localLines = (Read-Result).TrimEnd() -split '\r?\n'
$coordinates = '^\[\d+, \d+ \u00b7 \d+ \u00d7 \d+\]  '
$headingLine = $coordinates + 'Blue Notebook 417$'
$buttonLine = $coordinates + 'Next$'
# OCR can omit the small Next button. Its HWND, class and name are checked separately.
if ($localLines.Count -notin @(2,3) -or $localLines[0] -cnotlike 'Local OCR *' -or
    $localLines[1] -cnotmatch $headingLine -or ($localLines.Count -eq 3 -and $localLines[2] -cnotmatch $buttonLine)) {
    throw 'Local OCR did not confirm exactly the expected board text'
}

Focus-Fixture $p
$instruction = 'Find only the middle word of the three-part painted heading in window 2, then focus window 1.'
Set-Field 'Computer instruction' $instruction
Press-Control 'Plan from image'
Wait-Until { (Find-Control 'Capture preview').Current.IsEnabled } 'board capture review'
$captureReview = "Switch to $boardDescription and capture its client area locally? Only choose a read-only window without private data. Review the image before sharing.`n`n$instruction"
if (((Read-Result) -replace '\r\n', "`n") -cne $captureReview) {
    throw 'Capture review did not identify the selected board and exact instruction'
}
Assert-BoardFixture
Approve-Step 'Capture preview' $Board
Wait-Until { (Find-Control 'Share for planning').Current.IsEnabled } 'board image preview'
if ([DesktopFixture]::GetForegroundWindow() -ne $Board.MainWindowHandle) {
    throw 'The board lost foreground after capture'
}
Focus-Fixture $p
$shareReview = "Share this numbered still and task once with Codex to propose steps? Review the plan before anything runs.`n$boardDescription`nCheck the entire image for private data. May use provider quota.`n`n$instruction"
if (((Read-Result) -replace '\r\n', "`n") -cne $shareReview) {
    throw 'Share review did not identify the selected board and exact instruction'
}
Assert-BoardFixture
Press-Control 'Share for planning'

$deadline = [datetime]::UtcNow.AddSeconds(95)
while (!(Find-Control 'Run workflow')) {
    if ((Find-Control 'Cannot plan this task. Check the Codex selection and sign-in.') -or
        (Find-Control 'Use up to 32 supported steps with selected windows. A transfer must come last.')) {
        throw 'Live board plan rejected'
    }
    if ($p.HasExited -or [datetime]::UtcNow -gt $deadline) { throw 'Live board plan unavailable' }
    Start-Sleep -Milliseconds 200
}
$expectedPlan = "Run these steps in order? A field replacement needs separate confirmation.`n`n1. find Notebook $dot $boardDescription`n2. focus  $dot $destinationDescription"
if (((Read-Result) -replace '\r\n', "`n") -cne $expectedPlan) {
    throw 'Live board proposal did not contain exactly find Notebook in window 2 followed by focus window 1'
}
try {
    Approve-Step 'Run workflow' $Destination
    Wait-Until { Find-Control 'Workflow complete' } 'live board workflow'
    $result = Read-Result
    if (!$result.Contains('Blue Notebook 417') -or !$result.Contains('Local OCR') -or
        !$result.Contains("1 $dot FixtureMessage $dot In front") -or
        [DesktopFixture]::GetForegroundWindow() -ne $Destination.MainWindowHandle -or
        [IO.File]::ReadAllText($messageLog) -cne 'Unchanged') {
        throw 'Expected verified board OCR, destination focus and an unchanged message'
    }
} finally {
    Remove-Item -LiteralPath (Join-Path $qa 'running') -ErrorAction SilentlyContinue
}
'PASS live Codex board proposal, local OCR and verified destination focus'
