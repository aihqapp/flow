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

# Only direct, complete, scoped clauses can introduce an app. No process
# discovery runs in this test, and provider output remains numeric only.
$type=$asm.GetType('Flow.ComputerPane',$true)
$inbox=$type.GetMethod('ParseInbox',[Reflection.BindingFlags]'NonPublic,Static')
foreach($text in 'Open Calculator','Compute 125 times 8','Clear calc values','Open Notes','Maximize Notes','Where do I create a new note?','Click it'){
    if(!$inbox.Invoke($null,@($text))){throw "Missing desktop operation for $text"}
}
foreach($text in 'Do not clear calc values','Open Notes?','Click it?','Click it twice','Compute 1 / 0','Open Notes then delete a file','Open calculator.exe /x','Run calc'){
    if($inbox.Invoke($null,@($text))){throw "Unexpected desktop authorization for $text"}
}
'PASS bounded Windows inbox app requests and rejection of out-of-scope effects'
$flags=[Reflection.BindingFlags]'NonPublic,Static'
$split=$type.GetMethod('Clauses',$flags)
$named=$type.GetMethod('NamedTarget',$flags)
function Named-App([string]$Line,[string]$Operation) {
    $argsForName=@($Line,$null)
    $app=$named.Invoke($null,$argsForName)
    if ($app -and $Operation -and $argsForName[1] -ne $Operation) {
        throw "Unexpected operation for $Line"
    }
    $app
}
$prefaced=$split.Invoke($null,@('Now, please focus app FixtureDraft.'))
if ($prefaced.Length -ne 1 -or (Named-App $prefaced[0] 'focus') -cne 'FixtureDraft') {
    throw 'Introductory comma split a single clause'
}
$goal='Switch to app FixtureDraft, then list controls in it then switch to app FixtureMessage then list controls in it and then go back.'
$parts=$split.Invoke($null,@($goal))
if ($parts.Length -ne 5 -or $parts[4] -ne 'go back' -or
    (Named-App $parts[0] 'focus') -cne 'FixtureDraft' -or
    (Named-App $parts[2] 'focus') -cne 'FixtureMessage') { throw 'Named sequence was parsed incorrectly' }
$natural='Inspect the controls in FixtureDraft, switch to FixtureMessage and inspect its controls, then return to FixtureDraft.'
$parts=$split.Invoke($null,@($natural))
if ($parts.Length -ne 4 -or (Named-App $parts[0] 'list controls in') -cne 'FixtureDraft' -or
    (Named-App $parts[1] 'focus') -cne 'FixtureMessage' -or $parts[2] -ne 'inspect its controls' -or
    $parts[3] -ne 'return to FixtureDraft') { throw 'Natural inspection sequence was parsed incorrectly' }
if ((Named-App 'Maximise FixtureDraft' 'maximize') -cne 'FixtureDraft') {
    throw 'Geometry request did not resolve a named app'
}
foreach($line in 'Do not switch to app Draft','Switch to app Draft if open','Focus app Draft?',
    'Focus app Draft and Message','Focus app C:\Draft','Focus app Draft.exe','Read app Draft','Focus app *',
    'Inspect the controls in Draft or Message','Do not inspect controls in Draft','Inspect its controls',
    'Switch to the other app','Inspect controls in it','Inspect controls in Draft unless hidden') {
    if(Named-App $line){ throw 'Ambiguous name expanded workflow scope' }
}
Assert-Routine $goal @('focus 1','focus 2','focus 1')
Assert-Routine $natural @('focus 1','focus 2','focus 1')
$negated=$split.Invoke($null,@('Inspect controls in FixtureDraft, then do not switch to FixtureMessage.'))
if ($negated.Length -ne 2 -or !(Named-App $negated[0] 'list controls in') -or (Named-App $negated[1])) {
    throw 'A negated clause was lost or converted into an affirmative operation'
}
'PASS named inspection and geometry boundaries, cross-app sequences and provider isolation'

# Resolve an in-plan number without adding it to the selected scope.
$instanceFlags=[Reflection.BindingFlags]'NonPublic,Instance'
$windowType=$asm.GetType('Flow.DesktopWindow',$true)
$pane=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($type)
$provisional=[Runtime.Serialization.FormatterServices]::GetUninitializedObject($windowType)
$targets=[Array]::CreateInstance($windowType,1)
$targets[0]=$provisional
$local=$type.GetMethod('LocalStep',$instanceFlags)
$parsed=$local.Invoke($pane,@('read 1',$null,$null,$targets,$null,$null))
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
    if (Named-App $replacement) { throw "Correction expanded an ambiguous request: $line" }
}
$namedTargets=[Array]::CreateInstance($windowType,2)
$namedTargets[0]=$provisional
$namedTargets[1]=$previous
$appName=$windowType.GetField('AppName',$instanceFlags)
$appName.SetValue($provisional,'FixtureDraft')
$appName.SetValue($previous,'FixtureMessage')
foreach ($line in 'Show controls in app FixtureMessage','Return to FixtureMessage','Go back to app FixtureMessage') {
    $parsed=$local.Invoke($pane,@($line,$null,$null,$namedTargets,$null,$null))
    if (!$parsed -or ![Object]::ReferenceEquals(
        $parsed.GetType().GetField('Window',$instanceFlags).GetValue($parsed),$previous)) {
        throw "Named follow-up did not resolve the unique selected window: $line"
    }
}
$followUp=$split.Invoke($null,@('Switch to FixtureMessage and maximize this window'))
$first=$local.Invoke($pane,@($followUp[0],$null,$null,$namedTargets,$null,$null))
$current=$first.GetType().GetField('Window',$instanceFlags).GetValue($first)
foreach ($line in $followUp[1],'Inspect controls in this app') {
    $parsed=$local.Invoke($pane,@($line,$first,$provisional,$namedTargets,$current,$current))
    if (!$parsed -or ![Object]::ReferenceEquals(
        $parsed.GetType().GetField('Window',$instanceFlags).GetValue($parsed),$previous)) {
        throw "In-plan reference did not follow the preceding switch: $line"
    }
}
if (Named-App 'Return to app Missing') { throw 'Returning to an app expanded workflow scope' }
$appName.SetValue($provisional,'FixtureMessage')
if ($local.Invoke($pane,@('Show controls in app FixtureMessage',$null,$null,$namedTargets,$null,$null))) {
    throw 'Two matching apps resolved a named follow-up'
}
foreach ($line in 'Read it','Switch to the other one','Return to the previous window') {
    if ($local.Invoke($pane,@($line,$null,$null,$namedTargets,$null,$null))) {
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
