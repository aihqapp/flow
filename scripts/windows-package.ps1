# Assemble an unsigned package for validation. Distribution needs a matching signing identity.
param(
    [Parameter(Mandatory)][string]$HostBinary,
    [Parameter(Mandatory)][string]$Destination,
    [ValidateSet("x64","arm64")][string]$Architecture = "x64",
    [string]$Helpers = "target/release",
    [version]$Version = "0.1.0.0"
)
$ErrorActionPreference = "Stop"
# Check the actual PE32+ image, since an MSVC default stack can launch and
# pass status checks but overflow the UI thread on the first Ask capture.
$reader = [IO.BinaryReader]::new([IO.File]::OpenRead((Resolve-Path -LiteralPath $HostBinary).Path))
try {
    $reader.BaseStream.Position = 0x3c
    $reader.BaseStream.Position = $reader.ReadUInt32()
    if ($reader.ReadUInt32() -ne 0x4550) { throw "Invalid Windows host" }
    $reader.BaseStream.Position += 20 # COFF header
    $optionalHeader = $reader.BaseStream.Position
    if ($reader.ReadUInt16() -ne 0x20b) { throw "Expected a 64-bit Windows host" }
    $reader.BaseStream.Position = $optionalHeader + 72 # SizeOfStackReserve
    if ($reader.ReadUInt64() -lt 8MB) { throw "Rebuild the voice host with the Flow capture stack reserve" }
} finally { $reader.Dispose() }
$tool = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/*/x64/makeappx.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (!$tool) { throw "Windows SDK MakeAppx is required" }
if (Test-Path -LiteralPath $Destination) { throw "Choose a fresh output directory" }
$root = (New-Item -ItemType Directory -Path $Destination).FullName
$layout = (New-Item -ItemType Directory -Path "$root/layout").FullName
& "$PSScriptRoot/windows-workspace.ps1" -Output "$layout/FlowWorkspace.exe"
Copy-Item -LiteralPath $HostBinary -Destination "$layout/FlowVoice.exe"
foreach ($file in "flow.exe","flow-control.exe") {
    Copy-Item -LiteralPath "$Helpers/$file" -Destination $layout
}
foreach ($file in "LICENSE","THIRD_PARTY_NOTICES.md") {
    Copy-Item -LiteralPath "upstream/hex/$file" -Destination $layout
}
Add-Type -AssemblyName System.Drawing
$icon = [System.Drawing.Icon]::new((Resolve-Path "upstream/hex/resources/windows/hex.ico").Path, 256, 256)
try {
    foreach ($size in 44,50,150) {
        $bitmap = [System.Drawing.Bitmap]::new($icon.ToBitmap(), $size, $size)
        try { $bitmap.Save("$layout/Logo$size.png", [System.Drawing.Imaging.ImageFormat]::Png) }
        finally { $bitmap.Dispose() }
    }
} finally { $icon.Dispose() }
@"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
 xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
 xmlns:uap5="http://schemas.microsoft.com/appx/manifest/uap/windows10/5"
 xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
 IgnorableNamespaces="uap uap5 rescap">
 <Identity Name="aihqapp.FlowVoice.Development" Publisher="CN=Flow Voice Development" Version="$Version" ProcessorArchitecture="$Architecture"/>
 <Properties><DisplayName>Flow Voice Development</DisplayName><PublisherDisplayName>AIHQ</PublisherDisplayName><Logo>Logo50.png</Logo></Properties>
 <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
 <Resources><Resource Language="en-us"/></Resources>
 <Applications>
  <Application Id="FlowVoice" Executable="FlowVoice.exe" EntryPoint="Windows.FullTrustApplication">
   <uap:VisualElements DisplayName="Flow Voice Development" Description="Local dictation and speech" BackgroundColor="transparent" Square150x150Logo="Logo150.png" Square44x44Logo="Logo44.png"/>
   <Extensions>
    <uap5:Extension Category="windows.appExecutionAlias" Executable="FlowVoice.exe" EntryPoint="Windows.FullTrustApplication">
     <uap5:AppExecutionAlias><uap5:ExecutionAlias Alias="FlowVoice.exe"/></uap5:AppExecutionAlias>
    </uap5:Extension>
   </Extensions>
  </Application>
 </Applications>
 <Capabilities><rescap:Capability Name="runFullTrust"/><DeviceCapability Name="microphone"/></Capabilities>
</Package>
"@ | Set-Content -Encoding utf8 "$layout/AppxManifest.xml"
$package = "$root/FlowVoice-$Version-$Architecture.msix"
& $tool.FullName pack /d $layout /p $package /o
if ($LASTEXITCODE) { throw "MSIX packaging failed" }
& $tool.FullName unpack /p $package /d "$root/expanded" /o
if ($LASTEXITCODE) { throw "MSIX extraction failed" }
foreach ($file in Get-ChildItem $layout -File) {
    if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash "$root/expanded/$($file.Name)").Hash) {
        throw "MSIX payload mismatch for $($file.Name)"
    }
}
Get-FileHash $package
