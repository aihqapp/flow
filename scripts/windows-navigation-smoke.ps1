# Run on an interactive desktop with an extracted Windows build, never a live profile.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$exe=(Resolve-Path "$Layout/FlowVoice.exe").Path
$bin=Split-Path $exe
$workspace=Join-Path $bin 'FlowWorkspace.exe'
if(Get-Process FlowVoice,FlowWorkspace -ErrorAction Ignore | Where-Object {$_.Path -in $exe,$workspace}) {
    throw 'Use a separate extracted layout'
}
$base=[IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa=Join-Path $base ('Flow navigation '+[guid]::NewGuid())
$env:FLOW_ENGINE_DIR="$qa\engine"
$env:FLOW_DATA_DIR="$qa\data"
$env:CODEX_HOME="$qa\codex"
$env:HOME=$env:USERPROFILE=$qa
$env:APPDATA="$qa\AppData\Roaming"
$env:LOCALAPPDATA="$qa\AppData\Local"
$env:HEX_AUDIO_FIXTURE=(Resolve-Path "$PSScriptRoot/../upstream/hex/tests/fixtures/vocabulary/audio/distractor-01.wav").Path
if((Get-FileHash -LiteralPath $env:HEX_AUDIO_FIXTURE).Hash -ne '2888a2220be34810571c7bc7bb0d379281ec12864d6b07ec91cf197a55d78533'){throw 'Unexpected fixture'}
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SettingsChild {
    delegate bool Callback(IntPtr h,IntPtr arg);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent,Callback cb,IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rect r);
    struct Rect {public int left,top,right,bottom;}
    public static IntPtr Find(IntPtr parent,int host) {
        IntPtr result=IntPtr.Zero;
        EnumChildWindows(parent,(h,a)=>{
            int pid;Rect r;
            if(GetWindowThreadProcessId(h,out pid)!=0 && pid==host && IsWindowVisible(h) &&
               GetClientRect(h,out r) && r.right>400 && r.bottom>300) result=h;
            return result==IntPtr.Zero;
        },IntPtr.Zero);
        return result;
    }
}
'@
function Read-HostReport([string]$arguments) {
    $psi=[Diagnostics.ProcessStartInfo]::new($exe,$arguments)
    $psi.UseShellExecute=$false
    $psi.CreateNoWindow=$true
    $psi.RedirectStandardOutput=$psi.RedirectStandardError=$true
    $q=[Diagnostics.Process]::Start($psi)
    try {
        $v=$q.StandardOutput.ReadToEndAsync()
        $q.BeginErrorReadLine()
        if(!$q.WaitForExit(14000) -or $q.ExitCode){throw "Failed $arguments"}
        return $v.Result|ConvertFrom-Json
    } finally {
        if(!$q.HasExited){$q.Kill()}
        $q.Dispose()
    }
}
function Await-State($condition,$label) {
    $until=[datetime]::UtcNow.AddSeconds(20)
    while(!(& $condition)) {
        if($hostProcess.HasExited -or [datetime]::UtcNow -ge $until){throw "Missing $label"}
        Start-Sleep -Milliseconds 125
    }
}
function Get-Control($label) {
    $w.FindFirst(4,[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$label))
}
function Invoke-Action($label) {
    Await-State {(Get-Control $label).Current.IsEnabled} $label
    (Get-Control $label).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
try {
    $null=New-Item -ItemType Directory -Path $qa
    foreach($dir in $env:APPDATA,$env:LOCALAPPDATA,$env:CODEX_HOME){[void][IO.Directory]::CreateDirectory($dir)}
    $null=Read-HostReport 'flow-usage 0 0'
    $sample='Please review the design before Friday.'
    $row=@{id=1;timestamp_ms=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds();kind='dictation';raw_text=$sample;final_text=$sample;audio_ms=2800}
    [IO.File]::WriteAllText("$qa\engine\history.json",(@{version=1;next_id=2;entries=@($row)}|ConvertTo-Json -Depth 6))
    [IO.File]::WriteAllText("$qa\engine\onboarding-complete",'done')
    [IO.File]::WriteAllText("$qa\engine\settings.json",'{"release_microphone_while_idle":true}')
    $hostProcess=Start-Process $exe -ArgumentList app -PassThru
    Await-State {
        $script:ws=Get-Process FlowWorkspace -ErrorAction Ignore|Where-Object Path -eq $workspace
        $ws.MainWindowTitle -eq 'Flow Home'
    } 'Home on launch'
    if((Read-HostReport 'status --json').pid -ne $hostProcess.Id){throw 'Unexpected engine'}
    if(!$ws.WaitForInputIdle(10000)){throw 'Workspace busy'}
    $w=[Windows.Automation.AutomationElement]::FromHandle($ws.MainWindowHandle)
    Invoke-Action 'Transform preview'
    Await-State {(Get-Control 'Text to transform')} 'Transforms'
    $v=(Get-Control 'Text to transform').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    if($v.Current.Value -cne $sample){throw 'Wrong history preview'}
    Invoke-Action 'Clear'
    Invoke-Action 'Writing styles'
    Await-State {(Get-Control 'Default style').Current.IsEnabled} 'Default style'
    $switch=(Get-Control 'Default style').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if($switch.Current.ToggleState -ne 'On'){$switch.Toggle()}
    foreach($style in 'Casual','Verbatim','Notes','Polished'){
        Await-State {(Get-Control $style).Current.IsEnabled} $style
        (Get-Control $style).GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        Await-State {
            $report=Read-HostReport 'settings list --json'
            ($report.settings|Where-Object key -eq 'labs.dictation_style_choice').value -eq $style
        } "saved $style"
    }
    'PASS Home, local preview handoff and four saved writing styles'
    $frame=$ws.MainWindowHandle
    foreach($label in 'Annotate','General','Output','History','Meetings','Labs','Annotate',"What's new"){
        Invoke-Action $label
        Await-State {
            $ws.Refresh()
            $hostProcess.Refresh()
            $ws.MainWindowHandle -eq $frame -and $ws.MainWindowTitle -eq "Flow $label" -and
                $hostProcess.Responding -and [SettingsChild]::Find($frame,$hostProcess.Id) -ne [IntPtr]::Zero -and
                $w.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Current.WindowVisualState -eq 'Normal'
        } $label
        $signal=Start-Process $workspace -ArgumentList home -PassThru
        if(!$signal.WaitForExit(6000) -or $signal.ExitCode){throw 'Return signal failed'}
        Await-State {
            $ws.Refresh()
            $ws.MainWindowTitle -eq 'Flow Home' -and [SettingsChild]::Find($frame,$hostProcess.Id) -eq [IntPtr]::Zero -and
                $w.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Current.WindowVisualState -eq 'Normal'
        } 'return to original workspace'
        "PASS $label and return"
    }
} finally {
    if($ws -and !$ws.HasExited){[void]$ws.CloseMainWindow();if(!$ws.WaitForExit(5000)){$ws.Kill();$ws.WaitForExit()}}
    if($hostProcess -and !$hostProcess.HasExited){
        try {
            if((Get-Content "$qa\engine\local-api.json" -Raw|ConvertFrom-Json).pid -eq $hostProcess.Id){
                $null=Read-HostReport 'quit --json'
            }
        } finally {if(!$hostProcess.WaitForExit(15000)){$hostProcess.Kill();$hostProcess.WaitForExit()}}
    }
    # Returning Home starts a usage read. Confirm all short-lived clients of
    # this disposable installation have exited before releasing the fixture.
    $drain=[Diagnostics.Stopwatch]::StartNew()
    while(Get-Process FlowVoice,FlowWorkspace -ErrorAction Ignore | Where-Object {$_.Path -in $exe,$workspace}) {
        if($drain.Elapsed.TotalSeconds -ge 16){throw 'Bundled settings process still running after teardown'}
        Start-Sleep -Milliseconds 100
    }
    if((Resolve-Path -LiteralPath $qa).Path -ne $qa -or [IO.Path]::GetDirectoryName($qa) -ne $base.TrimEnd('\')){throw 'Unexpected test root'}
    Remove-Item -LiteralPath $qa -Recurse
}
