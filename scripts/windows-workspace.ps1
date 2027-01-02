param([Parameter(Mandatory)][string]$Output,[switch]$DriveFixture)
$ErrorActionPreference = 'Stop'
$framework = "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
$speech = Get-Item "$env:WINDIR/Microsoft.NET/assembly/GAC_MSIL/System.Speech/v4.0_*/System.Speech.dll"
$refs = @("PresentationCore","PresentationFramework","WindowsBase","UIAutomationClient","UIAutomationTypes") | ForEach-Object { "/r:$framework/WPF/$_.dll" }
$metadata = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/UnionMetadata/10.*/Windows.winmd" |
    Sort-Object { [version]$_.Directory.Name } -Descending | Select-Object -First 1
if (!$metadata) { throw "Windows SDK metadata is required for local OCR" }
$refs += @("/r:$($metadata.FullName)", "/r:System.Drawing.dll", "/r:System.Runtime.dll",
    "/r:System.Runtime.WindowsRuntime.dll", "/r:System.Runtime.InteropServices.WindowsRuntime.dll")
$files = (Get-ChildItem "$PSScriptRoot/../windows/*.cs").FullName
$kind=@('/target:winexe')
if ($DriveFixture) {
    $kind=@('/target:exe','/main:Flow.GoogleDrive')
    $files+= (Resolve-Path "$PSScriptRoot/../tests/fixtures/WindowsDrive.cs").Path
}
& "$framework/csc.exe" /nologo @kind /platform:anycpu /optimize+ /codepage:65001 /langversion:5 @refs "/r:$($speech.FullName)" /r:System.Xaml.dll /r:System.Windows.Forms.dll /r:System.Web.Extensions.dll /r:System.Security.dll "/win32icon:$PSScriptRoot/../upstream/hex/resources/windows/hex.ico" "/out:$Output" @files
if ($LASTEXITCODE) { throw "Flow workspace compilation failed" }
