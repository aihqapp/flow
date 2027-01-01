# Run in a fresh PowerShell process. A disposable CLI emulates the keyring boundary.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
$flow=(Resolve-Path -LiteralPath "$Layout\flow.exe").Path
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa=Join-Path $base ("Flow private "+[guid]::NewGuid())
$profileDir="$qa\AppData\Local\FlowIsolatedCodex"
function Request($Body,[switch]$Existing) {
    $start=[Diagnostics.ProcessStartInfo]::new($flow,"desktop")
    $start.UseShellExecute=$false
    $start.RedirectStandardInput=$true
    $start.RedirectStandardOutput=$true
    $start.RedirectStandardError=$true
    $start.EnvironmentVariables.Clear()
    foreach ($key in 'SystemRoot','WINDIR'){ $start.EnvironmentVariables[$key]=[Environment]::GetEnvironmentVariable($key) }
    $start.EnvironmentVariables['PATH']="$qa\tools;$env:WINDIR\System32"
    foreach ($key in 'HOME','USERPROFILE','TEMP','TMP'){ $start.EnvironmentVariables[$key]=$qa }
    $start.EnvironmentVariables['APPDATA']="$qa\AppData\Roaming"
    $start.EnvironmentVariables['LOCALAPPDATA']="$qa\AppData\Local"
    $start.EnvironmentVariables['FLOW_ENGINE_DIR']="$qa\engine"
    $start.EnvironmentVariables['CODEX_HOME']="$qa\original"
    if (!$Existing) { $start.EnvironmentVariables['CODEX_API_KEY']='synthetic-only' }
    $p=[Diagnostics.Process]::Start($start)
    try {
        $p.StandardInput.WriteLine(($Body | ConvertTo-Json -Compress))
        if (!$p.WaitForExit(15000)) { throw 'Helper timeout' }
        if ($p.ExitCode -ne 0) { throw 'Helper failed' }
        $p.StandardOutput.ReadToEnd() | ConvertFrom-Json
    } finally {
        if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
        $p.Dispose()
    }
}
try {
    $null=New-Item -ItemType Directory -Path $qa
    foreach ($dir in 'tools','original','AppData\Local','AppData\Roaming') {
        $null=[IO.Directory]::CreateDirectory("$qa\$dir")
    }
    [IO.File]::WriteAllText("$qa\original\auth.json","fixture-sentinel")
    [IO.File]::WriteAllText("$qa\original\config.toml",'model = "synthetic-model"')
    @'
using System;
using System.IO;
class FakeCodex {
    static string Env(string key) { return Environment.GetEnvironmentVariable(key); }
    static int Main(string[] args) {
        string qa = Path.GetDirectoryName(AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\'));
        string home = Env("CODEX_HOME");
        if (home == Path.Combine(qa,"original")) {
            if (Env("CODEX_API_KEY") != null || Env("HOME") == qa || Env("HOME") == home ||
                File.Exists(Path.Combine(Env("HOME"),"auth.json")) ||
                File.ReadAllText(Path.Combine(home,"auth.json")) != "fixture-sentinel") return 5;
            foreach (string arg in new[]{"exec","--ignore-user-config","--ignore-rules","--ephemeral",
                "read-only","project_doc_max_bytes=0","skills.include_instructions=false",
                "memories.use_memories=false","computer_use","hooks","plugins","shell_tool"})
                if (Array.IndexOf(args,arg) < 0) return 6;
            File.WriteAllText(args[Array.IndexOf(args,"--output-last-message")+1],"{\"steps\":[\"Focus 1\"]}");
            File.AppendAllText(Path.Combine(qa,"calls"),"existing ");
            return 0;
        }
        if (home != Path.Combine(qa,@"AppData\Local\FlowIsolatedCodex\account") ||
            Env("HOME") == home || Env("HOME") == qa || Env("TMP") != Env("HOME") ||
            Env("CODEX_API_KEY") != null || File.Exists(Path.Combine(home,"auth.json")) ||
            args[0] != "-c" || args[1] != "cli_auth_credentials_store=\"keyring\"") return 2;
        if(args[3] != "skills.bundled.enabled=false" || args[5] != "skills.include_instructions=false") return 4;
        string action = args[6];
        if (action == "login" && args.Length == 8) action = args[7];
        if (action == "login") {
            // Hosted runners are elevated. Their default owner can be
            // Administrators, unlike a standard user's CLI cache. Create
            // both fixture levels with the user SID and a private ACL.
            var security = new System.Security.AccessControl.DirectorySecurity();
            var user = System.Security.Principal.WindowsIdentity.GetCurrent().User;
            security.SetOwner(user);
            security.SetAccessRuleProtection(true,false);
            security.AddAccessRule(new System.Security.AccessControl.FileSystemAccessRule(
                user,System.Security.AccessControl.FileSystemRights.FullControl,
                System.Security.AccessControl.InheritanceFlags.ContainerInherit |
                System.Security.AccessControl.InheritanceFlags.ObjectInherit,
                System.Security.AccessControl.PropagationFlags.None,
                System.Security.AccessControl.AccessControlType.Allow));
            Directory.CreateDirectory(Path.Combine(home,"skills"),security);
            Directory.CreateDirectory(Path.Combine(home,@"skills\.system"),security);
        }
        if (action == "exec") {
            if (Array.IndexOf(args,"--ephemeral") < 0 || Array.IndexOf(args,"--ignore-user-config") < 0 ||
                Array.IndexOf(args,"synthetic-model") < 0 || Array.IndexOf(args,"read-only") < 0 ||
                Array.IndexOf(args,"shell_tool") < 0 || Array.IndexOf(args,"hooks") < 0) return 3;
            int output = Array.IndexOf(args,"--output-last-message");
            bool visual = Array.IndexOf(args,"--image") >= 0;
            File.WriteAllText(args[output+1],visual ? "{\"text\":\"fixture\"}" : "{\"steps\":[\"Focus 1\"]}");
        }
        File.AppendAllText(Path.Combine(qa,"calls"),action+" ");
        return 0;
    }
}
'@ | Set-Content -LiteralPath "$qa\fixture.cs" -Encoding UTF8
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo "/out:$qa\tools\codex.exe" "$qa\fixture.cs"
    if ($LASTEXITCODE) { throw 'Fixture compilation failed' }
    $login=@{op='isolatedlogin';action='login';confirm=$false}
    if ((Request $login).event -ne 'error' -or (Test-Path "$qa\calls")) {throw 'Login without consent'}
    $login.confirm=$true
    if ((Request $login).action -ne 'login') {
        $ran=Test-Path -LiteralPath "$qa\calls"
        throw "Login failed (mock CLI completed at least once: $ran)"
    }
    $workflow=@{op='workflow';goal='Focus 1';share=$true}
    if ((Request $workflow).event -ne 'workflow') {throw 'Workflow did not use isolated login'}
    $visual=@{op='visual';question='Explain';share=$true;png='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a2noAAAAASUVORK5CYII='}
    if ((Request $visual).event -ne 'visual') {throw 'Visual task did not use isolated login'}
    [IO.File]::WriteAllText("$profileDir\account\config.toml",'model = "unexpected"')
    if ((Request $workflow).event -ne 'error') {throw 'Accepted untrusted configuration'}
    Remove-Item -LiteralPath "$profileDir\account\config.toml"
    $login.action='logout'
    if ((Request $login).action -ne 'logout' -or (Test-Path "$profileDir\enabled")) {throw 'Logout failed'}
    if ((Request $workflow -Existing).event -ne 'workflow') {throw 'Existing session not reused'}
    if ([IO.File]::ReadAllText("$qa\calls") -ne 'login status exec exec logout existing ' -or
        [IO.File]::ReadAllText("$qa\original\auth.json") -ne 'fixture-sentinel') {throw 'Unexpected profile change'}
    'PASS isolated login, status, workflow and image use, config rejection and logout via mock CLI'
} finally {
    if ((Resolve-Path -LiteralPath $qa).Path -ne $qa -or [IO.Path]::GetDirectoryName($qa) -ne $base.TrimEnd('\')) { throw 'Unexpected fixture path' }
    Remove-Item -LiteralPath $qa -Recurse
}
