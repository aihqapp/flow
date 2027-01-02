# Synthetic maps and disposable history only. No network or personal profile.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationCore,PresentationFramework,WindowsBase
$asm=[Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$static=[Reflection.BindingFlags]'NonPublic,Static'
$read=$asm.GetType('Flow.GoogleDrive',$true).GetMethod('Read',$static)
$summary=$asm.GetType('Flow.HomePane',$true).GetMethod('Summary',$static)
$shortcut=$asm.GetType('Flow.HomePane',$true).GetMethod('WindowsShortcut',$static)
foreach($example in @(
    @('left-option','Left Alt'),@('right-option','Right Alt'),@('control+option+space','Ctrl + Alt + Space'),
    @('left-command+right-shift+v','Left Win + Right Shift + V'),@('f12','F12')
)) {
    if($shortcut.Invoke($null,@($example[0])) -cne $example[1]) {throw 'Incorrect Windows shortcut label'}
}
'PASS Windows shortcut names and sides'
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

$recent=$asm.GetType('Flow.RecentHistory',$true)
$decode=$recent.GetMethod('Decode',$static)
$private='{"enabled":true,"entries":[{"at":1,"text":"sk-abcdefghijklmno"},{"at":2,"text":"Blue\n  caf\u00e9"}]}'
$view=$decode.Invoke($null,@($private))
if($view.Items.Count -ne 1 -or $view.Items[0].Item2 -cne ("Blue caf"+[char]233)){throw 'Sensitive preview or whitespace normalization failure'}
if($decode.Invoke($null,@($private.Replace('true','false'))).Items.Count){throw 'Disabled snapshot displayed'}

$hostPath=(Resolve-Path -LiteralPath "$Layout/FlowVoice.exe").Path
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$dir=Join-Path $base ("Flow home "+[guid]::NewGuid())
function Read-HomeReport([string]$command,[switch]$MissingEngine) {
    $start=[Diagnostics.ProcessStartInfo]::new($hostPath,$command)
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $start.StandardOutputEncoding=[Text.Encoding]::UTF8
    $start.EnvironmentVariables['FLOW_ENGINE_DIR']="$dir/engine"
    $start.EnvironmentVariables['FLOW_DATA_DIR']="$dir/data"
    if($MissingEngine) {
        $start.EnvironmentVariables.Remove('FLOW_ENGINE_DIR')
        $start.EnvironmentVariables['APPDATA']="$dir/roaming"
        $start.EnvironmentVariables['LOCALAPPDATA']="$dir/local"
    }
    $p=[Diagnostics.Process]::Start($start)
    try {
        $reply=$p.StandardOutput.ReadToEndAsync()
        $p.BeginErrorReadLine()
        if(!$p.WaitForExit(10000)){throw 'Home report timed out'}
        if($MissingEngine) {
            if(!$p.ExitCode -or $reply.Result){throw 'Isolated preview fell back to default profile'}
            return
        }
        if($p.ExitCode -ne 0){throw 'Home report unavailable'}
        $reply.Result
    } finally {
        if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
        $p.Dispose()
    }
}
try {
    $null=New-Item -ItemType Directory -Path $dir
    Read-HomeReport 'flow-recent' -MissingEngine
    $empty=Read-HomeReport 'flow-recent'
    if($decode.Invoke($null,@($empty)).Items.Count -or !(Test-Path "$dir/engine")){throw 'Expected empty profile'}
    $now=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $entries=foreach($i in 1..10) {
        $time=if($i -eq 8){1}else{$now}
        $text=if($i -eq 10){'password hidden'}elseif($i -eq 9){'cancelled'}elseif($i -eq 8){'expired'}else{"cafe $i "+('x'*200)}
        @{id=$i;timestamp_ms=$time;kind='dictation';cancelled=($i -eq 9);final_text=$text;raw_text='hidden-original';application='hidden-app';audio_ms=500}
    }
    $entries+=@(
        @{id=11;timestamp_ms=$now;kind='dictation';final_text=('boundary-draft '+('x'*141)+' gsk_fixtureonlytoken');raw_text='ordinary raw';application='editor'},
        @{id=12;timestamp_ms=$now;kind='dictation';final_text='protected-draft';raw_text='ordinary raw';application='B i t w a r d e n.exe'},
        @{id=13;timestamp_ms=$now;kind='dictation';final_text='raw-draft';raw_text=(('x'*170)+' verification code');application='editor'}
    )
    # Filtered-only dates cannot consume any of the four daily groups.
    $entries+=foreach($offset in 1..6) {
        $time=([DateTimeOffset]([DateTime]::Today.AddDays(-$offset).AddHours(12))).ToUnixTimeMilliseconds()
        $text=if($offset -le 2){"filtered-draft $offset"}else{"Earlier fixture $offset"}
        $app=if($offset -le 2){'Bitwarden'}else{'editor'}
        @{id=(13+$offset);timestamp_ms=$time;kind='dictation';final_text=$text;raw_text='ordinary raw';application=$app}
    }
    $json=@{version=1;next_id=20;entries=$entries}|ConvertTo-Json -Depth 5 -Compress
    [IO.File]::WriteAllText("$dir/engine/history.json",$json)
    $report=Read-HomeReport 'flow-recent'
    $view=$decode.Invoke($null,@($report))
    if($report -match 'expired|cancelled|hidden|password|boundary-draft|protected-draft|raw-draft|filtered-draft|Earlier fixture 6' -or
        $view.Items.Count -ne 8 -or $view.Items[7].Item2 -ne 'Earlier fixture 5' -or
        $view.Items[0].Item2 -notlike 'cafe 7 *' -or $view.Items[0].Item2.Length -ne 160){throw 'Unexpected retained previews'}
    if((Read-HomeReport 'flow-usage 0 0') -match 'cafe|expired|cancelled|hidden|password'){throw 'Text leaked into usage'}
    [IO.File]::WriteAllText("$dir/engine/settings.json",'{"history_retention":"off"}')
    $off=Read-HomeReport 'flow-recent'
    if($decode.Invoke($null,@($off)).Enabled -or $off -match 'cafe|expired|cancelled|hidden|password'){throw 'History off leaked previews'}
    'PASS local-only history, disabled retention, sensitive and cancelled text, expiry, order and preview limits'
} finally {
    if((Resolve-Path -LiteralPath $dir).Path -ne $dir -or [IO.Path]::GetDirectoryName($dir) -ne $base.TrimEnd('\')){throw 'Unexpected fixture directory'}
    Remove-Item -LiteralPath $dir -Recurse
}
