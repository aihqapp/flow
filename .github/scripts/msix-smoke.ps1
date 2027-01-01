# Disposable hosted runner only. Never sign or upload a release here.
$ErrorActionPreference = "Stop"
if ($env:RUNNER_ENVIRONMENT -ne "github-hosted" -or $env:RUNNER_OS -ne "Windows") {
    throw "Requires a disposable GitHub Windows VM"
}
$name = "aihqapp.FlowVoice.Development"
if (Get-AppxPackage -Name $name) { throw "Expected clean VM" }
$tool = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/*/x64/signtool.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (!$tool) { throw "Missing SDK signing tool" }
$cert = New-SelfSignedCertificate -Type Custom -Subject "CN=Flow Voice Development" -KeyUsage DigitalSignature -KeyExportPolicy NonExportable -CertStoreLocation Cert:\CurrentUser\My -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3","2.5.29.19={text}") -NotAfter (Get-Date).AddDays(1)
$thumb = $cert.Thumbprint
try {
    $public = Export-Certificate -Cert $cert -FilePath "$env:RUNNER_TEMP/fixture.cer"
    Import-Certificate -FilePath $public.FullName -CertStoreLocation Cert:\LocalMachine\TrustedPeople
    $env:FLOW_ENGINE_DIR = "$env:RUNNER_TEMP/fixture-engine"
    $env:FLOW_DATA_DIR = "$env:RUNNER_TEMP/fixture-data"
    New-Item -ItemType Directory -Path $env:FLOW_ENGINE_DIR
    $probe = "$env:FLOW_ENGINE_DIR/probe"
    foreach ($version in "0.1.0.0","0.1.0.1") {
        $package = "$env:RUNNER_TEMP/$version.msix"
        Copy-Item -LiteralPath "target/$version/FlowVoice-$version-x64.msix" -Destination $package
        & $tool.FullName sign /fd SHA256 /sha1 $thumb $package
        if ($LASTEXITCODE) { throw "Fixture signing failed" }
        Add-AppxPackage -Path $package
        $app = Get-AppxPackage -Name $name
        if ($app.Version -ne $version) { throw "Wrong installed version" }
        $help = "$env:RUNNER_TEMP/help-$version.txt"
        $err = "$env:RUNNER_TEMP/error-$version.txt"
        $process = Start-Process -FilePath "$($app.InstallLocation)/FlowVoice.exe" -ArgumentList "--help" -RedirectStandardOutput $help -RedirectStandardError $err -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -ne 0 -or !(Select-String -LiteralPath $help -SimpleMatch "Usage: FlowVoice" -Quiet)) {
            Get-Content -LiteralPath $err -TotalCount 10
            throw ("Installed CLI failed (0x{0:X8})" -f $process.ExitCode)
        }
        if ($version -eq "0.1.0.0") { Set-Content -LiteralPath $probe -Value "fixture" }
        if ((Get-Content -LiteralPath $probe) -ne "fixture") { throw "Missing profile marker" }
    }
} finally {
    try {
        Get-AppxPackage -Name $name | Remove-AppxPackage
    } finally {
        $trusted = "Cert:\LocalMachine\TrustedPeople\$thumb"
        if (Test-Path -LiteralPath $trusted) { Remove-Item -LiteralPath $trusted }
        Remove-Item -LiteralPath "Cert:\CurrentUser\My\$thumb" -DeleteKey
    }
}
if (Get-AppxPackage -Name $name) { throw "Package remains registered" }
