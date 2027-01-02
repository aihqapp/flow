# Windows PowerShell -STA. Never show the pane or start a helper or microphone.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
$env:FLOW_DATA_DIR=[IO.Path]::GetTempPath()
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$assembly=[Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$type=$assembly.GetType('Flow.ComputerPane',$true)
$pane=[Activator]::CreateInstance($type)
$flags=[Reflection.BindingFlags]'Instance,NonPublic'
function Get-PaneField([string]$name) { $type.GetField($name,$flags).GetValue($pane) }
# The card moves between HWNDs. Its full request must remain readable
# without a popup that can keep tracking the previous presentation source.
$longRequest='Verify this selection. '*60
$type.GetMethod('ShowRequest',$flags).Invoke($pane,@($longRequest))
$card=Get-PaneField requestCard
if($card.ToolTip -or $card.Child -isnot [Windows.Controls.ScrollViewer] -or
    $card.Child.Content.Text -cne $longRequest){throw 'Request must be accessible inline'}
$type.GetMethod('ClearRequest',$flags).Invoke($pane,@())
if($card.Child.Content.Text){throw 'Cleared request retained'}
$consent=$type.GetField('voiceConsent',$flags)
$command=$type.GetMethod('VoiceCommand',$flags)
$change=$type.GetMethod('Change',$flags)
$stageType=$type.GetNestedType('Stage',[Reflection.BindingFlags]::NonPublic)
function Set-PaneStage([string]$name) {
    $change.Invoke($pane,@([Enum]::Parse($stageType,$name),'fixture'))
}
$mode=Get-PaneField mode
$mode.SelectedIndex=3
$talk=Get-PaneField speak
Set-PaneStage Working
if($talk.IsEnabled){throw 'Reviewed editor unexpectedly accepted voice input while working'}
$type.GetField('floating',$flags).SetValue($pane,[Windows.Window]::new())
Set-PaneStage Working
if(!$talk.IsEnabled -or $talk.Content -ne 'Interrupt'){throw 'No floating interruption affordance'}
$canWatch=$type.GetMethod('SpeechWatchAllowed',$flags)
if($canWatch.Invoke($pane,@($true))){throw 'Workflow could start watching without consent'}
$script:ranWithoutMic=$false
$run=[Action]{ $script:ranWithoutMic=$true }
$type.GetMethod('RunWithSpeechInterruption',$flags).Invoke($pane,@($run))
if(!$script:ranWithoutMic -or (Get-PaneField speechWatch)){throw 'Unconsented workflow did not run without a microphone'}
$watching=$type.GetField('watchingSpeech',$flags)
$ready=$type.GetField('speechWatchReady',$flags)
foreach($stage in 'Review','Consent','Idle'){
    Set-PaneStage Working
    $watching.SetValue($pane,$true)
    $ready.SetValue($pane,$true)
    (Get-PaneField interruptionStatus).Text='Microphone on'
    Set-PaneStage $stage
    if((Get-PaneField watchingSpeech) -or (Get-PaneField speechWatchReady) -or (Get-PaneField interruptionStatus).Text){
        throw "Speech interruption stayed armed on transition to $stage"
    }
}
foreach($stage in 'Review','Consent'){
    Set-PaneStage $stage
    if($talk.IsEnabled){throw 'Voice must not decide a review or sharing prompt'}
}
Set-PaneStage Idle
$consent.SetValue($pane,$true)
$deferred=$type.GetField('afterSpeechWatch',$flags)
$deferred.SetValue($pane,[Action]{throw 'Deferred microphone started after opt-out'})
$hands=Get-PaneField handsFree
$hands.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Primitives.ToggleButton]::UncheckedEvent))
if($deferred.GetValue($pane)){throw 'Opt-out retained queued microphone callback'}
# After onset, a stale callback may never take the microphone back.
$quiet=$type.GetField('waitingForQuiet',$flags)
$done=$type.GetMethod('CompleteInterruption',$flags)
$quiet.SetValue($pane,$true)
$done.Invoke($pane,@($false,$true,$null))
if($quiet.GetValue($pane) -or $consent.GetValue($pane) -or (Get-PaneField recording)){throw 'Missing quiet proof rearmed audio'}
foreach($case in 'typing','stop','review'){
    $quiet.SetValue($pane,$true)
    (Get-PaneField interruptionStatus).Text='Microphone on'
    switch($case){
        'typing' { (Get-PaneField input).Text='draft' }
        'stop' { $type.GetMethod('Cancel',$flags).Invoke($pane,@()) }
        'review' { Set-PaneStage Review }
    }
    if($quiet.GetValue($pane) -or (Get-PaneField interruptionStatus).Text){throw "Pending correction survived $case"}
    $before=(Get-PaneField status).Text
    $done.Invoke($pane,@($true,$true,$null))
    if((Get-PaneField recording) -or (Get-PaneField status).Text -ne $before){throw "Stale callback after $case"}
    (Get-PaneField input).Clear()
    Set-PaneStage Idle
}
$consent.SetValue($pane,$true)
$context=$type.GetField('lastWorkflow',$flags)
$context.SetValue($pane,'verified result')
foreach($text in 'stopwatch','finish that report','pause listening to music','cancel the last change'){
    if($command.Invoke($pane,@($text,$true))){throw 'A partial match was treated as a session command'}
}
if(!$command.Invoke($pane,@(' Pause listening! ',$true)) -or $consent.GetValue($pane) -or
    $context.GetValue($pane) -ne 'verified result'){throw 'Pause should disarm recording and retain context'}
$consent.SetValue($pane,$true)
$type.GetField('speaking',$flags).SetValue($pane,$true)
$before=Get-PaneField audio
$draft=Get-PaneField input
$watching.SetValue($pane,$true)
$ready.SetValue($pane,$true)
$draft.Text='correction'
if((Get-PaneField speaking) -or (Get-PaneField watchingSpeech) -or
    (Get-PaneField audio) -eq $before -or $draft.Text -ne 'correction'){
    throw 'Typed takeover did not invalidate pending audio'
}
$draft.Text='Finish.'
$type.GetMethod('SendInput',$flags).Invoke($pane,@())
if($context.GetValue($pane) -or $consent.GetValue($pane) -or (Get-PaneField status).Text -ne 'Stopped'){
    throw 'Finish retained stale context or consent'
}
'PASS floating interruption, microphone consent and teardown, review isolation, spoken pause, typed takeover and Finish'
