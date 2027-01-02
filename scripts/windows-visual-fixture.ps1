# Called by windows-desktop-smoke.ps1 with a new disposable profile.
param([Parameter(Mandatory)][string]$Layout,[Parameter(Mandatory)][string]$Scratch)
$ErrorActionPreference = 'Stop'
if ($env:USERPROFILE -ne $Scratch -or $env:FLOW_DATA_DIR -ne "$Scratch\data") {throw 'Missing isolated profile'}
$tools = "$Scratch\tools"
$null = New-Item -ItemType Directory -Path $tools,"$Scratch\codex"
$null = [IO.Directory]::CreateDirectory("$Scratch\AppData\Local")
$null = [IO.Directory]::CreateDirectory("$Scratch\AppData\Roaming")
@'
using System;
using System.Drawing;
using System.IO;
class VisualFixture {
    static int Main(string[] args) {
        var folder = AppDomain.CurrentDomain.BaseDirectory;
        int index = Array.IndexOf(args, "--image");
        int output = Array.IndexOf(args, "--output-last-message");
        if (output < 0 || Array.IndexOf(args,"--ephemeral") < 0 ||
            Array.IndexOf(args,"read-only") < 0 || Array.IndexOf(args,"--ignore-user-config") < 0) return 2;
        var prompt = Console.In.ReadToEnd();
        if (index < 0) {
            if (!prompt.Contains("Arrange selected windows 1 and 2") || prompt.Contains("Blue caf\u00E9")) return 6;
            File.WriteAllText(args[output+1], "{\"steps\":[\"Maximize 1\",\"Restore 1\",\"List controls in 2\"]}");
            return 0;
        }
        File.AppendAllText(Path.Combine(folder, "requests"), "x");
        bool plan = prompt.Contains("Locate the notebook on this board");
        if (plan && (!prompt.Contains("\"imageWindow\":1") || prompt.Contains("FixtureBoard"))) return 7;
        if (!plan && !prompt.Contains("Explain this board")) return 3;
        using (var image = new Bitmap(args[index+1])) {
            if (image.Width < 350 || image.Height < 100 || image.Width < image.Height * 2) return 4;
            int dark = 0;
            for (int y=0; y<image.Height/2; y++)
                for(int x=0; x<image.Width; x++)
                    if (image.GetPixel(x,y).GetBrightness() < 0.2) dark++;
            if (dark < 100) return 5;
        }
        if (prompt.Contains("pause")) System.Threading.Thread.Sleep(30000);
        File.WriteAllText(args[output+1], plan ? "{\"steps\":[\"Find Notebook in 1\"]}" :
            "{\"text\":\"Wide board with dark marks above.\"}");
        return 0;
    }
}
'@ | Set-Content "$tools\fixture.cs" -Encoding utf8
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /r:System.Drawing.dll "/out:$tools\codex.exe" "$tools\fixture.cs" | Out-Host
if ($LASTEXITCODE) { throw 'Visual fixture compilation failed' }
$start = [Diagnostics.ProcessStartInfo]::new("$Layout\FlowWorkspace.exe","computer")
$start.UseShellExecute = $false
$start.EnvironmentVariables["PATH"] = "$tools;$env:WINDIR\System32;$env:WINDIR"
$start.EnvironmentVariables["CODEX_HOME"] = "$Scratch\codex"
$start.EnvironmentVariables["APPDATA"] = "$Scratch\AppData\Roaming"
$start.EnvironmentVariables["LOCALAPPDATA"] = "$Scratch\AppData\Local"
$start.EnvironmentVariables.Remove("CODEX_API_KEY")
$start.EnvironmentVariables.Remove("OPENAI_API_KEY")
[Diagnostics.Process]::Start($start)
