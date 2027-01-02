# Opt-in. Speaks a short test phrase with the bundled helper and a disposable
# host. Use a synthetic WAV containing sustained speech or a brief echo.
param([Parameter(Mandatory)][string]$Layout,[Parameter(Mandatory)][int]$HostPid,
      [ValidateSet('interrupt','echo','quiet','cancel','pause')][string]$Case='interrupt')
$ErrorActionPreference='Stop'
foreach($var in 'FLOW_ENGINE_DIR','FLOW_DATA_DIR','HEX_AUDIO_FIXTURE'){
    if(![IO.Path]::IsPathRooted([Environment]::GetEnvironmentVariable($var))){throw 'Expected disposable fixture paths'}
}
$bin=(Resolve-Path -LiteralPath $Layout).Path
$discovery=Get-Content -LiteralPath "$env:FLOW_ENGINE_DIR/local-api.json" -Raw|ConvertFrom-Json
if($discovery.pid -ne $HostPid -or (Get-Process -Id $HostPid).Path -ne "$bin\FlowVoice.exe"){throw 'Unexpected host'}
$state=Get-Content -LiteralPath "$env:FLOW_ENGINE_DIR/logs/live.ndjson"|ForEach-Object{$_|ConvertFrom-Json}|Where-Object kind -eq state|Select-Object -Last 1
if($state.device -ne 'Audio fixture' -or $state.state -ne 'listening'){throw 'Synthetic microphone required'}
# Bind a test AppDomain to the verified layout. The helper must match
# the running host exactly. No harness files enter the installation.
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$dir=Join-Path $base ("Flow playback "+[guid]::NewGuid())
$null=New-Item -ItemType Directory $dir
try {
    $f="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
    & "$f/csc.exe" /nologo /platform:x64 "/r:$f/WPF/WindowsBase.dll" "/out:$dir/PlaybackTest.exe" "$PSScriptRoot\..\tests\fixtures\PlaybackTest.cs"
    if($LASTEXITCODE){throw 'Playback fixture compilation failed'}
    & "$dir/PlaybackTest.exe" $Case $bin
    if($LASTEXITCODE){throw 'Playback check failed'}
} finally {
    $item=Get-Item -LiteralPath $dir
    if($item.FullName -ne $dir -or $item.Parent.FullName -ne $base.TrimEnd('\') -or $item.LinkType){throw 'Unexpected directory'}
    Remove-Item -LiteralPath $dir -Recurse
}
