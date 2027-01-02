# Offline authorization tests. Never open a window or dispatch an action.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm=[Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$gate=$asm.GetType('Flow.ComputerPane',$true).GetMethod('ExactRoutine',[Reflection.BindingFlags]'NonPublic,Static')
function Assert-Routine([string]$Goal,[string[]]$Steps,[bool]$Allowed=$false) {
    $arguments=[object[]]::new(2)
    $arguments[0]=$Goal
    $arguments[1]=$Steps
    if ($gate.Invoke($null,$arguments) -ne $Allowed) { throw "Unexpected authorization for $Goal" }
}
$exact='Maximize window 1 then focus window 2'
$pair=@('maximize 1','focus 2')
Assert-Routine $exact $pair $true
Assert-Routine 'RESTORE 2, and then Focus 1' @('restore 2','focus 1') $true
Assert-Routine 'Do not maximize window 1, focus window 2' $pair
Assert-Routine 'Do not maximize window 1, focus window 2' @('maximize 1')
Assert-Routine 'If the app is ready, maximize window 1' @('maximize 1')
Assert-Routine 'Maximize window 1?' @('maximize 1')
Assert-Routine 'Maximize window 1 unless hidden' @('maximize 1')
Assert-Routine 'Focus 1 then do not maximize window 1' @('focus 1','maximize 1')
Assert-Routine $exact @('focus 2','maximize 1')
Assert-Routine $exact @('maximize 1','maximize 1','focus 2')
Assert-Routine $exact @('maximize 1','maximize 1')
Assert-Routine $exact @('maximize 1')
Assert-Routine $exact @('maximize 1','focus 3')
Assert-Routine 'Read window 1' @('read 1')
Assert-Routine 'Focus window 1' @('focus 1','focus 1')
Assert-Routine 'Focus window 1' @()
Assert-Routine ((@('focus 1')*33) -join ' then ') (@('focus 1')*33)
'PASS exact routine authorization, negation, ambiguity, count, order and scope'

# Only direct, complete focus clauses can introduce an app. No process
# discovery runs in this test, and provider output remains numeric only.
$type=$asm.GetType('Flow.ComputerPane',$true)
$flags=[Reflection.BindingFlags]'NonPublic,Static'
$split=$type.GetMethod('Clauses',$flags)
$named=$type.GetMethod('NamedFocus',$flags)
$goal='Switch to app FixtureDraft, then list controls in it then switch to app FixtureMessage then list controls in it and then go back.'
$parts=$split.Invoke($null,@($goal))
if ($parts.Length -ne 5 -or $parts[4] -ne 'go back' -or
    $named.Invoke($null,@($parts[0])) -cne 'FixtureDraft' -or
    $named.Invoke($null,@($parts[2])) -cne 'FixtureMessage') { throw 'Named sequence was parsed incorrectly' }
foreach($line in 'Do not switch to app Draft','Switch to app Draft if open','Focus app Draft?',
    'Focus app Draft and Message','Focus app C:\Draft','Focus app Draft.exe','Read app Draft','Focus app *') {
    if($named.Invoke($null,@($line))){ throw 'Ambiguous name expanded workflow scope' }
}
Assert-Routine $goal @('focus 1','focus 2','focus 1')
'PASS named focus boundaries, cross-app sequence and provider isolation'

# Resolve an in-plan number without adding it to the selected scope.
$instanceFlags=[Reflection.BindingFlags]'NonPublic,Instance'
$windowType=$asm.GetType('Flow.DesktopWindow',$true)
$pane=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($type)
$provisional=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($windowType)
$targets=[Array]::CreateInstance($windowType,1)
$targets[0]=$provisional
$local=$type.GetMethod('LocalStep',$instanceFlags)
$parsed=$local.Invoke($pane,@('read 1',$null,$null,$targets,$null))
if (!$parsed -or ![Object]::ReferenceEquals(
    $parsed.GetType().GetField('Window',$instanceFlags).GetValue($parsed),$provisional)) {
    throw 'The numeric follow-up could not resolve the provisional window'
}
$parse=$type.GetMethod('ParseStep',$flags)
$empty=[Array]::CreateInstance($windowType,0)
if ($parse.Invoke($null,@('read 1',$empty))) { throw 'An empty committed scope resolved a window' }

$previous=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($windowType)
$remember=$type.GetMethod('RememberNavigation',$instanceFlags)
$remember.Invoke($pane,@($previous))
$remember.Invoke($pane,@($provisional))
$remember.Invoke($pane,@($provisional))
if (![Object]::ReferenceEquals($type.GetField('backWindow',$instanceFlags).GetValue($pane),$previous) -or
    $type.GetField('lastVerified',$instanceFlags).GetValue($pane)) {
    throw 'Selecting windows did not preserve the previous window independently of the last verified operation'
}
'PASS provisional number resolution and independent navigation history'

$correction=$type.GetMethod('Correction',$flags)
foreach ($pair in @(
    @('Actually, switch to app FixtureDraft','switch to app FixtureDraft'),
    @('Wait, read that window','read that window'),
    @('No, the other one','the other one'),
    @('Instead, show controls in window two','show controls in window two')
)) {
    if ($correction.Invoke($null,@($pair[0])) -cne $pair[1]) {
        throw "Correction did not retain the requested replacement: $($pair[0])"
    }
}
foreach ($line in 'Do not switch to app FixtureDraft','If ready, switch to app FixtureDraft','Wait','No switching apps') {
    if ($correction.Invoke($null,@($line))) { throw "Unexpected correction: $line" }
}
foreach ($line in 'Actually, do not switch to app FixtureDraft','Wait, switch to app FixtureDraft if open') {
    $replacement=$correction.Invoke($null,@($line))
    if ($named.Invoke($null,@($replacement))) { throw "Correction expanded an ambiguous request: $line" }
}
$namedTargets=[Array]::CreateInstance($windowType,2)
$namedTargets[0]=$provisional
$namedTargets[1]=$previous
$appName=$windowType.GetField('AppName',$instanceFlags)
$appName.SetValue($provisional,'FixtureDraft')
$appName.SetValue($previous,'FixtureMessage')
foreach ($line in 'Show controls in app FixtureMessage','Return to FixtureMessage','Go back to app FixtureMessage') {
    $parsed=$local.Invoke($pane,@($line,$null,$null,$namedTargets,$null))
    if (!$parsed -or ![Object]::ReferenceEquals(
        $parsed.GetType().GetField('Window',$instanceFlags).GetValue($parsed),$previous)) {
        throw "Named follow-up did not resolve the unique selected window: $line"
    }
}
if ($named.Invoke($null,@('Return to app Missing'))) { throw 'Returning to an app expanded workflow scope' }
$appName.SetValue($provisional,'FixtureMessage')
if ($local.Invoke($pane,@('Show controls in app FixtureMessage',$null,$null,$namedTargets,$null))) {
    throw 'Two matching apps resolved a named follow-up'
}
foreach ($line in 'Read it','Switch to the other one','Return to the previous window') {
    if ($local.Invoke($pane,@($line,$null,$null,$namedTargets,$null))) {
        throw "Follow-up inferred a missing referent: $line"
    }
}
'PASS correction syntax and unresolved or duplicate references'

$retain=$type.GetMethod('RetainCorrectionContext',$instanceFlags)
$verified=$type.GetField('lastVerified',$instanceFlags)
$back=$type.GetField('backWindow',$instanceFlags)
foreach($verb in 'focus','list controls in','maximize','copy'){
    $confirmed=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($verified.FieldType)
    $verified.FieldType.GetField('Verb',$instanceFlags).SetValue($confirmed,$verb)
    $verified.SetValue($pane,$confirmed)
    $back.SetValue($pane,$previous)
    $retain.Invoke($pane,@($true))
    if(([bool]$verified.GetValue($pane) -ne ($verb -in 'focus','list controls in')) -or !$back.GetValue($pane)){throw "Unsafe context for $verb"}
    $retain.Invoke($pane,@($false))
    if($verified.GetValue($pane) -or $back.GetValue($pane)){throw 'Manual stop left correction context'}
}
'PASS only confirmed read or focus context survives speech interruption'
