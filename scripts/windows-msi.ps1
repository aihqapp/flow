# Build a per-user, x64 development MSI with WiX 3.14.1 from the validated layout.
param(
    [Parameter(Mandatory)][string]$Layout,
    [Parameter(Mandatory)][string]$WixTools,
    [Parameter(Mandatory)][string]$Destination,
    [Parameter(Mandatory)][version]$Version,
    [switch]$Fixture
)
$ErrorActionPreference = "Stop"
if ($Version.Build -lt 0 -or $Version.Revision -ge 0) { throw "Use a three-part MSI version" }
if (Test-Path -LiteralPath $Destination) { throw "Use a fresh output directory" }
$source = (Resolve-Path -LiteralPath $Layout).Path
$tools = (Resolve-Path -LiteralPath $WixTools).Path
$manifest = [xml](Get-Content -LiteralPath "$source/AppxManifest.xml" -Raw)
if ($manifest.Package.Identity.Name -ne "aihqapp.FlowVoice.Development" -or
    $manifest.Package.Identity.ProcessorArchitecture -ne "x64") {
    throw "Expected a staged Flow Voice x64 package"
}
$root = (New-Item -ItemType Directory -Path $Destination).FullName
$name = "Flow Voice"
$family = "C55CFE32-718A-405F-A6AB-440CC50F1D01"
$component = "BF4C5733-1231-4D74-88BD-06107C93BB01"
if ($Fixture) {
    $name = "Flow Voice Installer Fixture"
    $family = "BE3A3B30-62A1-412B-AD5B-717C0379AE45"
    $component = "AE497B4B-7C2A-43DE-9B20-3934CBCEC520"
}
$package = "$root/$name-$Version-x64.msi"
@"
<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">
 <Product Id="*" Name="$name" Manufacturer="AIHQ" Language="1033" Version="$Version" UpgradeCode="$family">
  <Package InstallerVersion="500" Compressed="yes" InstallScope="perUser" InstallPrivileges="limited" Platform="x64"/>
  <MajorUpgrade DowngradeErrorMessage="A newer version of $name is already installed."/>
  <MediaTemplate EmbedCab="yes" CompressionLevel="mszip"/>
  <Icon Id="FlowIcon.exe" SourceFile="`$(var.Icon)"/>
  <Property Id="ARPPRODUCTICON" Value="FlowIcon.exe"/>
  <Directory Id="TARGETDIR" Name="SourceDir">
   <Directory Id="LocalAppDataFolder">
   <Directory Id="LocalPrograms" Name="Programs">
    <Directory Id="INSTALLFOLDER" Name="$name">
     <Component Id="Application" Guid="$component" Win64="yes">
      <File Id="HostExe" Source="`$(var.Payload)\FlowVoice.exe"/>
      <File Id="Helper" Source="`$(var.Payload)\flow.exe"/>
      <File Id="Controller" Source="`$(var.Payload)\flow-control.exe"/>
      <File Id="Workspace" Source="`$(var.Payload)\FlowWorkspace.exe"/>
      <File Id="License" Source="`$(var.Payload)\LICENSE"/>
      <File Id="Notices" Source="`$(var.Payload)\THIRD_PARTY_NOTICES.md"/>
      <RegistryValue Root="HKCU" Key="Software\aihqapp\$name\Installer" Name="Version" Type="string" Value="[ProductVersion]" KeyPath="yes"/>
      <Shortcut Id="LaunchFlow" Directory="ProgramMenuFolder" Name="$name" Target="[#HostExe]" Arguments="app" WorkingDirectory="INSTALLFOLDER" Icon="FlowIcon.exe"/>
      <RemoveFolder Id="RemoveProgramsIfEmpty" Directory="LocalPrograms" On="uninstall"/>
      <RemoveFolder Id="RemoveApplication" On="uninstall"/>
     </Component>
    </Directory>
   </Directory>
   </Directory>
   <Directory Id="ProgramMenuFolder"/>
  </Directory>
  <Feature Id="All" Title="$name" Level="1">
   <ComponentRef Id="Application"/>
  </Feature>
 </Product>
</Wix>
"@ | Set-Content -LiteralPath "$root/Flow.wxs" -Encoding utf8
& "$tools/candle.exe" -nologo -arch x64 "-dPayload=$source" "-dIcon=$PSScriptRoot\..\upstream\hex\resources\windows\hex.ico" -out "$root/Flow.wixobj" "$root/Flow.wxs"
if ($LASTEXITCODE) { throw "MSI compilation failed" }
& "$tools/light.exe" -nologo -out $package "$root/Flow.wixobj"
if ($LASTEXITCODE) { throw "MSI validation failed" }
Get-FileHash -LiteralPath $package
