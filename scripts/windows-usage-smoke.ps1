# Only read synthetic, retained entries from a new engine profile.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
$app=(Resolve-Path -LiteralPath "$Layout\FlowVoice.exe").Path
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa=Join-Path $base ("Flow usage "+[guid]::NewGuid())
$engine="$qa\engine"
function Read-Usage([long]$Since=0,[long]$Id=0) {
    $start=[Diagnostics.ProcessStartInfo]::new($app,"flow-usage $Since $Id")
    $start.CreateNoWindow=$true
    $start.UseShellExecute=$false
    $start.EnvironmentVariables['FLOW_ENGINE_DIR']=$engine
    $start.EnvironmentVariables['FLOW_DATA_DIR']="$qa\data"
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $p=[Diagnostics.Process]::Start($start)
    try {
        $reply=$p.StandardOutput.ReadToEndAsync()
        if (!$p.WaitForExit(10000) -or $p.ExitCode -ne 0) { throw 'Failed to get usage' }
        if ($reply.Result -match 'secret|private|cancelled|expired|timestamp_ms|application') {throw 'Private value in usage report'}
        return $reply.Result|ConvertFrom-Json
    } finally {
        if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
        $p.Dispose()
    }
}
try {
    $null=New-Item -ItemType Directory -Path $qa
    if((Read-Usage).total.dictations -ne 0 -or !(Test-Path -LiteralPath $engine)){throw 'Fresh engine expected'}
    $now=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $rows=@"
{"version":1,"next_id":5,"entries":[
{"id":1,"timestamp_ms":1,"kind":"dictation","raw_text":"expired","final_text":"expired","audio_ms":80},
{"id":2,"timestamp_ms":$now,"kind":"dictation","raw_text":"secret","final_text":"private words","application":"private","audio_ms":1000},
{"id":3,"timestamp_ms":$now,"kind":"dictation","raw_text":"cancelled","final_text":"cancelled","audio_ms":1700,"cancelled":true},
{"id":4,"timestamp_ms":$now,"kind":"raw","raw_text":"private","final_text":"private","audio_ms":700}]}
"@
    [IO.File]::WriteAllText("$engine\history.json",$rows)
    $all=Read-Usage
    if($all.total.words -ne 3 -or $all.total.audioMs -ne 1700 -or $all.total.dictations -ne 2 -or $all.id -ne 4) {
        throw 'Incorrect retained totals'
    }
    $last=Read-Usage $now 2
    if($last.total.words -ne 1 -or $last.total.audioMs -ne 700 -or $last.total.dictations -ne 1) {throw 'Same-time cursor failed'}
    if((Read-Usage $last.since $last.id).total.dictations -ne 0) {throw 'Repeated contribution'}
    [IO.File]::WriteAllText("$engine\settings.json",'{"history_retention":"off"}')
    if((Read-Usage).total.words -ne 0) {throw 'History off did not prevent import'}
    'PASS Windows aggregate-only retained counts, cancellation, expiry, cursor replay and disabled history'
} finally {
    if((Resolve-Path -LiteralPath $qa).Path -ne $qa -or [IO.Path]::GetDirectoryName($qa) -ne $base.TrimEnd('\')){throw 'Unexpected fixture directory'}
    Remove-Item -LiteralPath $qa -Recurse
}
