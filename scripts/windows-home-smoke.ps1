# Synthetic aggregate maps only. No network, registry or user profile.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm=[Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$static=[Reflection.BindingFlags]'NonPublic,Static'
$read=$asm.GetType('Flow.GoogleDrive',$true).GetMethod('Read',$static)
$summary=$asm.GetType('Flow.HomePane',$true).GetMethod('Summary',$static)
$today=([DateTime]::Today-[DateTime]::new(1970,1,1)).Days
$local=$read.Invoke($null,@('{"total":{"words":120,"dictations":8,"audioMs":30000},"today":{"words":17},"day":0}'))
$local['day']=$today
$result=$summary.Invoke($null,@($local,60,$false))
if($result[0] -ne '17 words today' -or $result[1] -ne '120 total words' -or $result[2] -ne '8 dictations' -or
   $result[3] -ne '30 sec recorded' -or $result[4] -notlike '1 min estimated time saved at 60 *'){throw 'Wrong device usage'}
$local['day']=$today-1
if($summary.Invoke($null,@($local,60,$false))[0] -ne '0 words today'){throw 'Yesterday counted as today'}
$account=$read.Invoke($null,@('{"words":50,"dictations":3,"audioMs":90000,"today":24,"day":0}'))
$account['day']=$today
$result=$summary.Invoke($null,@($account,120,$true))
if($result[0] -ne '24 words today' -or $result[1] -ne '50 total words' -or $result[4] -notlike '0 sec estimated*'){throw 'Wrong account usage'}
'PASS Home daily rollover, separate account totals, typing speed and nonnegative savings'
$reading=$asm.GetType('Flow.AccuracyReading',$true)
$instance=[Reflection.BindingFlags]'NonPublic,Instance'
$lines=$reading.GetField('Sentences',$static).GetValue($null)
$length=$reading.GetField('Count',$static).GetValue($null)
if($lines.Count -ne 5 -or $length -ne 56){throw "Unexpected reference length $length"}
$review=$reading.GetMethod('Review',$instance)
$accept=$reading.GetMethod('Accept',$instance)
$model=[Activator]::CreateInstance($reading,$true)
if($review.Invoke($model,@(' ... ')) -ne -1){throw 'Empty recording accepted'}
if($review.Invoke($model,@('Could you review my changes before meeting on Friday extra?')) -ne 3){throw 'Edit distance failed'}
$script:scores=@()
$save=[Action[int]]{param($score) $script:scores+=$score}
for($i=0;$i -lt 5;$i++){
    $line=$lines[$i].ToUpperInvariant().Replace([char]39,[char]0x2019)
    if($i -eq 1){$line+=' extra'}
    if($review.Invoke($model,@($line)) -ne [int]($i -eq 1)){throw 'Wrong normalization or retry score'}
    if($script:scores.Count){throw 'Saved partial reading'}
    if($i -eq 4){
        $failed=$false
        try{$null=$accept.Invoke($model,@([Action[int]]{throw 'Unavailable'}))}catch{$failed=$true}
        if(!$failed){throw 'Lost failed save'}
    }
    $null=$accept.Invoke($model,@($save))
}
if($script:scores.Count -ne 1 -or $script:scores[0] -ne 98){throw 'Wrong final score'}
$local['accuracy']=$read.Invoke($null,@('{"percent":98,"measuredAt":1742340000000}'))
if($summary.Invoke($null,@($local,40,$false))[5] -notlike '*98%*'){throw 'Missing previous score'}
'PASS accuracy reference, empty audio, edits, normalization, retry, final-only save and previous score'
