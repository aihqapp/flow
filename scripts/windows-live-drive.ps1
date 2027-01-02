# Two fresh device identities. Writes only test-created records in Drive app data.
param([switch]$Live)
$ErrorActionPreference='Stop'
if(!$Live){throw 'Supply -Live to allow disposable Google Drive records.'}
$exe=Join-Path ([IO.Path]::GetTempPath()) ("FlowDriveTest-"+[guid]::NewGuid()+".exe")
try {
    & "$PSScriptRoot/windows-workspace.ps1" -Output $exe -DriveFixture
    & $exe --live-disposable
    if($LASTEXITCODE){throw 'Live Drive test failed'}
} finally {
    if(Test-Path -LiteralPath $exe){Remove-Item -LiteralPath $exe}
}
