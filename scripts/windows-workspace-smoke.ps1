# Run in a fresh PowerShell process. Target only the bundled workspace launched here.
param([Parameter(Mandatory)][string]$Layout, [switch]$TypedFinish)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$bin = (Resolve-Path -LiteralPath $Layout).Path
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa = Join-Path $base ("Flow café " + [guid]::NewGuid())
$p = $null
function Wait-Until($Condition,$Label) {
    $deadline = [datetime]::UtcNow.AddSeconds(40)
    while (!( & $Condition )) {
        if ($p.HasExited -or [datetime]::UtcNow -gt $deadline) { throw "Failed waiting for $Label" }
        Start-Sleep -Milliseconds 100
    }
}
function Find-FloatingComputer {
    $name = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty,'Flow · Computer Use · Reviewed tasks')
    $process = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ProcessIdProperty,$p.Id)
    $condition = [Windows.Automation.AndCondition]::new($name,$process)
    [Windows.Automation.AutomationElement]::RootElement.FindFirst(
        [Windows.Automation.TreeScope]::Children,$condition)
}
function Find-Control($Name) {
    $condition = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
    $w.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
}
function Set-Field($Name,$Value) {
    (Find-Control $Name).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Value)
}
function Press-Control($Name) {
    (Find-Control $Name).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Read-Chat {
    $filter = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Document)
    $doc = $w.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)
    if (!$doc) { return "" }
    $doc.GetCurrentPattern([Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(512)
}
try {
    New-Item -ItemType Directory $qa | Out-Null
    foreach ($folder in 'tools','codex','AppData/Local','AppData/Roaming') {
        New-Item -ItemType Directory "$qa/$folder" | Out-Null
    }
    git init --quiet "$qa/demo"
    if ($LASTEXITCODE) { throw 'Could not create disposable checkout' }
    $git = Split-Path (Get-Command git.exe).Source
    $env:FLOW_ENGINE_DIR="$qa\engine"
    $env:FLOW_DATA_DIR="$qa\data"
    $env:CODEX_HOME="$qa\codex"
    $env:USERPROFILE=$qa
    $env:HOME=$qa
    $env:APPDATA="$qa\AppData\Roaming"
    $env:LOCALAPPDATA="$qa\AppData\Local"
    $env:Path="$qa\tools;$git;$env:WINDIR\System32;$env:WINDIR"
    @'
using System;
using System.IO;
class Fixture {
    static int Main(string[] args) {
        int i = Array.IndexOf(args,"--output-last-message");
        if(i<0) return 2;
        var question=Console.In.ReadToEnd();
        if(question.Contains("slow")) System.Threading.Thread.Sleep(20000);
        Console.WriteLine("{\"type\":\"thread.started\",\"thread_id\":\"01930000-1111-7222-aaaa-deadbeef0000\"}");
        if (Array.IndexOf(args,"resume")<0) {
            Console.WriteLine("{\"type\":\"item.updated\",\"item\":{\"id\":\"a\",\"type\":\"agent_message\",\"phase\":\"commentary\",\"text\":\"private trace\"}}");
            Console.WriteLine("{\"type\":\"item.updated\",\"item\":{\"id\":\"b\",\"type\":\"agent_message\",\"phase\":\"final_answer\",\"text\":\"Blue notebook\"}}");
            Console.Out.Flush();
            for(int attempt=0;attempt<300;attempt++) {
                if(File.Exists("preview-observed")) break;
                System.Threading.Thread.Sleep(100);
            }
            if(!File.Exists("preview-observed")) return 3;
        }
        File.WriteAllText(args[i+1],"**Blue notebook**\n\n" + (Array.IndexOf(args,"resume")>=0?"Resumed":"First reply") + " · café");
        string answer = File.ReadAllText(args[i+1]);
        const string id = "01930000-1111-7222-aaaa-deadbeef0000";
        string turn = Array.IndexOf(args,"resume")>=0?"2":"1";
        string cwd = @"\\?\" + Directory.GetCurrentDirectory();
        string folder = Path.Combine(Environment.GetEnvironmentVariable("CODEX_HOME").Replace(@"\\?\",""),@"sessions\2026\12\27");
        Directory.CreateDirectory(folder);
        var path = Path.Combine(folder,"rollout-fixture-"+id+".jsonl");
        var acl = new System.Security.AccessControl.FileSecurity();
        var user = System.Security.Principal.WindowsIdentity.GetCurrent().User;
        acl.SetOwner(user);
        acl.SetAccessRuleProtection(true,false);
        acl.AddAccessRule(new System.Security.AccessControl.FileSystemAccessRule(user,System.Security.AccessControl.FileSystemRights.FullControl,System.Security.AccessControl.AccessControlType.Allow));
        var json = new System.Web.Script.Serialization.JavaScriptSerializer();
        using(var file=new FileStream(path,FileMode.OpenOrCreate, System.Security.AccessControl.FileSystemRights.FullControl, FileShare.None,4096,FileOptions.None,acl))
        using(var log=new StreamWriter(file)) {
            file.Seek(0,SeekOrigin.End);
            if(turn=="1") log.WriteLine(json.Serialize(new {type="session_meta",payload=new {id,source="exec",cwd}}));
            log.WriteLine(json.Serialize(new {type="event_msg",payload=new {type="task_started",turn_id=turn}}));
            log.WriteLine(json.Serialize(new {type="turn_context",payload=new {turn_id=turn,cwd}}));
            log.WriteLine(json.Serialize(new {type="event_msg",payload=new {type="item_completed",thread_id=id,turn_id=turn,item=new {type="UserMessage",content=new[]{new {type="text",text=question}}}}}));
            log.WriteLine(json.Serialize(new {type="event_msg",payload=new {type="task_complete",turn_id=turn,last_agent_message=answer}}));
        }
        Console.WriteLine("{\"type\":\"turn.completed\"}");
        return 0;
    }
}
'@ | Set-Content "$qa/fixture.cs" -Encoding utf8
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /r:System.Web.Extensions.dll /codepage:65001 "/out:$qa\tools\codex.exe" "$qa\fixture.cs"
    if ($LASTEXITCODE) { throw 'Fixture compiler failed' }
    $catalog = '{"op":"providers"}' | & "$bin/flow.exe" desktop | ConvertFrom-Json
    if (($catalog.providers | Where-Object id -eq codex).path -ne "$qa\tools\codex.exe") { throw 'Fixture provider was not selected' }
    $p = Start-Process "$bin/FlowWorkspace.exe" -ArgumentList ask -PassThru
    Wait-Until { $p.Refresh(); $p.MainWindowTitle -eq 'Flow Ask' -and $p.MainWindowHandle -ne 0 } 'workspace'
    $null = $p.WaitForInputIdle(10000)
    Start-Sleep -Milliseconds 600
    $w = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    Wait-Until { (Find-Control 'Open').Current.IsEnabled } 'provider scan'
    Set-Field 'Path to a trusted Git checkout' "$qa\demo"
    Press-Control Open
    Wait-Until { Find-Control Ready } 'project'
    Set-Field 'Optional chat name' 'notebook'
    foreach ($reply in 'First reply','Resumed','slow') {
        Set-Field 'Ask about this project' "Synthetic question $reply"
        if ((Find-Control Send).Current.IsEnabled) { throw 'Missing per-turn trust gate' }
        (Find-Control 'I trust this checkout').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Press-Control Send
        if ($reply -eq 'First reply') {
            Wait-Until { (Read-Chat).Contains('Blue notebook') } 'streaming preview'
            if ((Read-Chat).Contains('private trace')) { throw 'Commentary leaked into preview' }
            Set-Content -LiteralPath "$qa/demo/preview-observed" -Value 'ready'
        }
        if ($reply -eq 'slow') {
            Wait-Until { Get-Process codex -ErrorAction Ignore | Where-Object Path -eq "$qa\tools\codex.exe" } 'cancellable provider'
            Press-Control Cancel
            Wait-Until { Find-Control 'Stopped. Review the draft before sending.' } 'cancelled turn'
            Start-Sleep -Milliseconds 750
            if (Get-Process codex -ErrorAction Ignore | Where-Object Path -eq "$qa\tools\codex.exe") { throw 'Provider survived cancellation' }
        } else {
            Wait-Until { (Read-Chat).Contains("$reply · café") } $reply
            if ((Read-Chat).Contains('**Blue notebook**')) { throw 'Literal Markdown in formatted answer' }
        }
    }
    if (!$p.CloseMainWindow() -or !$p.WaitForExit(10000)) { throw 'Could not close Ask' }
    $p = Start-Process "$bin/FlowWorkspace.exe" -ArgumentList ask -PassThru
    Wait-Until { $p.Refresh(); $p.MainWindowTitle -eq 'Flow Ask' -and $p.MainWindowHandle -ne 0 } 'restarted workspace'
    $null = $p.WaitForInputIdle(10000)
    Start-Sleep -Milliseconds 600
    $w = [Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    Wait-Until { (Find-Control 'Open').Current.IsEnabled } 'provider scan'
    Set-Field 'Path to a trusted Git checkout' "$qa\demo"
    Press-Control Open
    Wait-Until { Find-Control Ready } 'reopened project'
    $picker = Find-Control 'Saved conversations'
    $container = $picker.GetCurrentPattern([Windows.Automation.ItemContainerPattern]::Pattern)
    $entry = $container.FindItemByProperty($null,[Windows.Automation.AutomationElement]::NameProperty,'notebook · codex')
    $entry.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Wait-Until { (Read-Chat).Contains('Resumed · café') } 'saved history'
    if ((Read-Chat).Contains('slow')) { throw 'Cancelled turn was saved' }
    if ((Read-Chat).Contains('**Blue notebook**')) { throw 'Lost formatting after restart' }
    if ([regex]::Matches((Read-Chat),'Blue notebook').Count -ne 2) { throw 'Duplicate or missing reply' }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class StopFixture {
    [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);
    [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr window, int id);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr id, IntPtr data);
}
'@
    $main = $p.MainWindowHandle
    if (![StopFixture]::RegisterHotKey(0, 7, 6, 0x7a)) { throw 'Test needs Ctrl+Shift+F11 free' }
    try {
        Press-Control 'Computer Use'
        Wait-Until { Find-Control 'Start on desktop' } 'Computer Use'
        Press-Control 'Task editor'
        Wait-Until { Find-Control 'Ready for a reviewed task' } 'task editor'
        Wait-Until { Find-Control 'Global stop unavailable · Use Stop or focus Flow and press Esc' } 'shortcut conflict'
        Press-Control Ask
        Wait-Until { Find-Control 'Saved conversations' } 'back to Ask'
    } finally { [void][StopFixture]::UnregisterHotKey(0, 7) }
    Press-Control 'Computer Use'
    if (Find-Control 'Task editor') { Press-Control 'Task editor' }
    Wait-Until { Find-Control 'Stop anywhere · Ctrl+Shift+F11' } 'global stop registration'
    Wait-Until { Find-Control 'Stopped' } 'task stopped on pane switch'
    # The server cannot see a request before explicit approval. Exercise
    # cancellation in the workspace and an approved read in the floating editor.
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
    $listener.Start()
    try {
        $url = "http://127.0.0.1:$($listener.LocalEndpoint.Port)/fixture"
        function Start-BrowserReview($phase, $taskUrl = $url) {
            $elapsed = [Diagnostics.Stopwatch]::StartNew()
            Set-Field 'Computer instruction' "Open $taskUrl then read page"
            Press-Control Send
            Wait-Until {
                if (Find-Control 'Task failed') {
                    $result = Find-Control 'Computer Use results and action review'
                    $reason = $result.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
                    # Never emit page observations, fixture paths or raw helper output.
                    $boundary = switch -Regex ($reason) {
                        'Install Chrome' { 'browser unavailable' }
                        'did not complete startup|protocol version' { 'initial protocol handshake' }
                        'temporary browser is hidden' { 'document hidden' }
                        'did not settle|during startup|one temporary tab|start blank' { 'initial tab' }
                        'stopped responding' { 'browser response deadline' }
                        'disconnected' { 'browser write' }
                        'lost the browser' { 'browser read' }
                        'pipe' { 'browser pipe' }
                        'denied|permissions|private|owner' { 'access control' }
                        'deadline|timed out' { 'timeout' }
                        'invalid|unsupported' { 'validation' }
                        default { 'helper error' }
                    }
                    throw "Browser $phase failed at $boundary after $($elapsed.ElapsedMilliseconds) ms"
                }
                (Find-Control 'Approve once').Current.IsEnabled
            } "browser review ($phase)"
            if ($listener.Pending()) { throw 'Browser requested the page before approval' }
            Write-Host "Browser $phase ready for review after $($elapsed.ElapsedMilliseconds) ms"
        }
        Start-BrowserReview 'editor cancellation'
        Press-Control Stop
        Wait-Until { Find-Control 'Stopped' } 'browser cancellation'
        Press-Control 'Start on desktop'
        Wait-Until { Find-Control 'Show on desktop' } 'active workspace'
        Wait-Until { Find-FloatingComputer } 'floating window'
        $w = Find-FloatingComputer
        $longUrl = "$url/" + ('synthetic-segment/' * 55)
        Start-BrowserReview 'floating stop' $longUrl
        $request = Find-Control 'Submitted instruction'
        $requestScroll = $request.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
        if (!$requestScroll.Current.VerticallyScrollable) { throw 'Long instruction did not scroll inline' }
        $requestScroll.SetScrollPercent([Windows.Automation.ScrollPattern]::NoScroll,100)
        Wait-Until { $requestScroll.Current.VerticalScrollPercent -eq 100 } 'end of submitted instruction'
        if (!(Find-Control 'Approve once').Current.IsEnabled) { throw 'Instruction scroll hid the review action' }
        # Deliver WM_HOTKEY only to the disposable workspace. No system-wide input.
        if (![StopFixture]::PostMessage($main, 0x312, 0x464c, 0x7a0006)) { throw 'Stop message failed' }
        Wait-Until { Find-Control 'Stopped' } 'floating emergency stop'
        if ($listener.Pending()) { throw 'Cancelled navigation reached the fixture' }
        Start-BrowserReview 'approved read'
        # Chromium may open a speculative connection before the one carrying
        # the GET. Reproduce that ordering and keep the original read budget.
        $idle = [Net.Sockets.TcpClient]::new()
        $clients = [Collections.Generic.List[Net.Sockets.TcpClient]]::new()
        try {
            $idle.Connect($listener.LocalEndpoint)
            $clients.Add($listener.AcceptTcpClient())
            Press-Control 'Approve once'
            Wait-Until { $listener.Pending() } 'approved navigation'
            $clock=[Diagnostics.Stopwatch]::StartNew()
            $client=$null
            while (!$client -and $clock.ElapsedMilliseconds -lt 5000) {
                if ($listener.Pending()) {
                    if ($clients.Count -ge 16) { throw 'Unexpected connection count' }
                    $clients.Add($listener.AcceptTcpClient())
                }
                foreach ($peer in $clients) {
                    if ($peer.Available -gt 0) { $client=$peer; break }
                }
                if (!$client) { Start-Sleep -Milliseconds 10 }
            }
            if (!$client) { throw 'No HTTP request on approved connections' }
            $client.ReceiveTimeout = [Math]::Max(1L,5000L-$clock.ElapsedMilliseconds)
            $stream = $client.GetStream()
            $reader = [IO.StreamReader]::new($stream)
            if ($reader.ReadLine() -notlike 'GET /fixture HTTP/*') { throw 'Wrong destination' }
            while ($reader.ReadLine()) {}
            $body = '<title>Flow fixture</title><link rel="icon" href="data:,"><h1>Blue Notebook 417</h1>'
            $response = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Length: $($body.Length)`r`nContent-Type: text/html`r`nConnection: close`r`n`r`n$body")
            $stream.Write($response,0,$response.Length)
        } finally {
            foreach ($peer in $clients) { $peer.Dispose() }
            $idle.Dispose()
        }
        # Progress and the follow-up both expose Pause. Wait for the final
        # question before acting, since WPF replaces the progress buttons.
        Wait-Until {
            if (!(Find-Control 'Ready for a follow-up') -or !(Find-Control Finish)) { return $false }
            $result = Find-Control 'Computer Use results and action review'
            $result -and $result.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value.Contains('Blue Notebook 417')
        } 'page readback and follow-up'
        Press-Control Pause
        Wait-Until { Find-Control Resume } 'pause'
        Press-Control Resume
        Wait-Until { Find-Control Finish } 'resume'
        if ($TypedFinish) {
            Set-Field 'Computer instruction' '  FiNiSh  '
            Press-Control Send
        } else {
            Press-Control Finish
        }
        Wait-Until { Find-Control Finished } 'finish'
        Press-Control 'Return to workspace'
        Wait-Until { !(Find-FloatingComputer) } 'return to editor'
        $w = [Windows.Automation.AutomationElement]::FromHandle($main)
    } finally { $listener.Stop() }
    'PASS Windows workspace, trust, Unicode, continuation, cancel and Computer Use'
} finally {
    if ($p -and !$p.HasExited) {
        # Closing a floating review returns to the main window. On assertion
        # failure close both windows of this fixture before removing its data.
        $p.Refresh()
        $overlay = Find-FloatingComputer
        if ($overlay) {
            $overlay.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
            Wait-Until { !(Find-FloatingComputer) } 'cleanup of floating review'
        }
        $null = $p.CloseMainWindow()
        if (!$p.WaitForExit(10000)) { throw 'Workspace failed to exit' }
    }
    if (Test-Path -LiteralPath $qa) {
        $resolved = (Resolve-Path -LiteralPath $qa).Path
        if ($resolved -ne $qa -or [IO.Path]::GetDirectoryName($resolved) -ne $base.TrimEnd('\')) { throw 'Unexpected fixture directory' }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
