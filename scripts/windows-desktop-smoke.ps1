# Run in a fresh PowerShell process. Target only the bundled workspace launched here.
param([Parameter(Mandatory)][string]$Layout,[switch]$WpfDestination,[switch]$LiveCodexWorkflow,[switch]$LiveCodexBoard)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$bin = (Resolve-Path -LiteralPath $Layout).Path
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa = Join-Path $base ("Flow café " + [guid]::NewGuid())
$p = $null
if ($LiveCodexWorkflow -or $LiveCodexBoard) {
    # Text-only workflow and painted-board sharing are separate opt-ins.
    if ($LiveCodexWorkflow -and $LiveCodexBoard) { throw 'Run each live fixture separately' }
    $cliHome = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $env:USERPROFILE '.codex' }
    $cliBin = Split-Path (Get-Command codex.exe -CommandType Application | Select-Object -First 1).Source
}
function Wait-Until($Condition,$Label) {
    $deadline = [datetime]::UtcNow.AddSeconds(14)
    while (!( & $Condition )) {
        if ($p.HasExited -or [datetime]::UtcNow -gt $deadline) {
            if($w -and !$p.HasExited){
                $texts=$w.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Text))
                $texts | ForEach-Object { $_.Current.Name } | Select-Object -Last 5 | Out-Host
                Read-Result | Out-Host
            }
            throw "Failed waiting for $Label"
        }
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

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DesktopFixture {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@
$children=@()
function Focus-Fixture($child) {
    $child.Refresh()
    $handle = if ($child -eq $p -and $w) { [IntPtr]$w.Current.NativeWindowHandle } else { $child.MainWindowHandle }
    if ($child.HasExited -or $handle -eq 0) {throw 'Lost fixture'}
    $null=[DesktopFixture]::SetForegroundWindow($handle)
    # Activation can precede the fixture's foreground grant. Retry only
    # between our own windows, under the same deadline and foreground check.
    Wait-Until {
        $front=[DesktopFixture]::GetForegroundWindow()
        if ($front -eq $handle) { return $true }
        if (!$child.HasExited -and $front -ne [IntPtr]::Zero -and
            ($children | Where-Object { !$_.HasExited -and $_.MainWindowHandle -eq $front })) {
            $null=[DesktopFixture]::SetForegroundWindow($handle)
        }
        return $false
    } "foreground $($child.ProcessName)"
}
function Select-Fixture($child,$number) {
    Focus-Fixture $p
    Press-Control 'Add window'
    Wait-Until { Find-Control 'Switch to your window within 10 seconds to select it.' } 'selection'
    Focus-Fixture $child
    Wait-Until { Find-Control "Added $number · $($child.ProcessName). Return to Flow to choose a task." } "window $number"
}
function Approve-Step($label,$child) {
    Wait-Until { (Find-Control $label).Current.IsEnabled } $label
    Focus-Fixture $p
    if($label -eq 'Run workflow') {
        # Exercise a real user gesture. InvokePattern alone does not give
        # Windows a last-input owner for the next foreground transition.
        Add-Type -AssemblyName System.Windows.Forms
        $button=Find-Control $label
        $button.SetFocus()
        if(!($button.Current.HasKeyboardFocus) -or [DesktopFixture]::GetForegroundWindow() -ne $p.MainWindowHandle) { throw 'Expected workflow button focus' }
        Set-Content "$qa/running" 'yes'
        [System.Windows.Forms.SendKeys]::SendWait(' ')
    } else { Press-Control $label }
    Wait-Until { [DesktopFixture]::GetForegroundWindow() -eq $child.MainWindowHandle } "switch to $($child.ProcessName)"
}
function Read-Result {
    (Find-Control 'Computer Use results and action review').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
}
try{
    $null=New-Item -ItemType Directory -Path $qa
    $env:FLOW_DATA_DIR="$qa\data"
    $env:FLOW_ENGINE_DIR="$qa\engine"
    $env:FLOW_TEST_PID="$PID"
    $env:HOME=$qa
    $env:USERPROFILE=$qa
    $env:APPDATA="$qa\roaming"
    $env:LOCALAPPDATA="$qa\local"
    @'
using System;
using System.Drawing;
using System.IO;
using System.Windows.Forms;
class Demo {
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(int pid);
    [STAThread] static void Main(string[] args) {
        var w=new Form {Text="Flow desktop "+args[0],ClientSize=new Size(660,200),BackColor=Color.White};
        if(args[0]=="Board"){
            w.Controls.Add(new Button{Text="Next",Left=10,Top=145});
            w.Paint += delegate(object sender,PaintEventArgs e) {
                using(var font=new Font("Arial",26)) e.Graphics.DrawString("Blue Notebook 417",font,Brushes.Black,25,24);
            };
        } else {
            var field=new TextBox{Left=10,Top=30,Width=310,AccessibleName=args[0],Text=args[0]=="Draft"?"Blue café 417":"Unchanged"};
            var check=new CheckBox{Left=10,Top=90,Text="Reviewed"};
            var folder=AppDomain.CurrentDomain.BaseDirectory;
            var log=Path.Combine(folder,args[0]+".txt");
            w.Activated += delegate {
                if(args[0]=="Message" && File.Exists(Path.Combine(folder,"delay"))) {
                    File.WriteAllText(Path.Combine(folder,"blocked"),"yes");
                    System.Threading.Thread.Sleep(1800);
                }
            };
            File.WriteAllText(log, field.Text);
            field.TextChanged += delegate { File.AppendAllText(log,"|"+field.Text); };
            var timer=new Timer{Interval=100};
            timer.Tick += delegate {
                if(args[0]=="Message" && File.Exists(Path.Combine(folder,"change"))){
                    timer.Stop(); field.Text="Changed externally";
                }
            };
            timer.Start();
            w.Controls.AddRange(new Control[]{field,check});
        }
        // Let the test driver return to the workspace after the user-facing step.
        w.Activated += delegate { if (!File.Exists(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"running"))) AllowSetForegroundWindow(int.Parse(Environment.GetEnvironmentVariable("FLOW_TEST_PID"))); };
        Application.Run(w);
    }
}
'@ | Set-Content "$qa\Form.cs" -Encoding utf8
    foreach($item in 'Draft','Message','Board'){
        if($WpfDestination -and $item -eq "Message"){
            $f="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
            & "$f\csc.exe" /nologo /target:winexe "/r:$f\WPF\PresentationCore.dll" "/r:$f\WPF\WindowsBase.dll" "/r:$f\WPF\PresentationFramework.dll" /r:System.Xaml.dll "/out:$qa\FixtureMessage.exe" "$PSScriptRoot\..\tests\fixtures\WpfDestination.cs"
        }else{
            & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /codepage:65001 /r:System.Drawing.dll /r:System.Windows.Forms.dll "/out:$qa\Fixture$item.exe" "$qa\Form.cs"
        }
        if($LASTEXITCODE){ throw 'Compilation failed' }
        $children+=Start-Process -FilePath "$qa\Fixture$item.exe" -ArgumentList $item -PassThru
    }
    if ($LiveCodexWorkflow -or $LiveCodexBoard) {
        $env:APPDATA="$qa\AppData\Roaming"
        $env:LOCALAPPDATA="$qa\AppData\Local"
        $start=[Diagnostics.ProcessStartInfo]::new("$bin\FlowWorkspace.exe","computer")
        $start.UseShellExecute=$false
        $start.EnvironmentVariables["PATH"]="$cliBin;$env:WINDIR\System32;$env:WINDIR"
        $start.EnvironmentVariables["CODEX_HOME"]=$cliHome
        $start.EnvironmentVariables.Remove("CODEX_API_KEY")
        $start.EnvironmentVariables.Remove("OPENAI_API_KEY")
        foreach ($dir in $env:APPDATA,$env:LOCALAPPDATA) { $null=[IO.Directory]::CreateDirectory($dir) }
        $p=[Diagnostics.Process]::Start($start)
    } else {
        $p=& "$PSScriptRoot/windows-visual-fixture.ps1" -Layout $bin -Scratch $qa
    }
    $children+=$p
    foreach($child in $children){ Wait-Until { $child.Refresh(); $child.MainWindowHandle -ne 0 } $child.ProcessName }
    Wait-Until { $p.Refresh(); $p.MainWindowTitle -eq 'Flow Computer Use' } 'Flow workspace'
    $w=[Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    Press-Control 'Task editor'
    $tools = (Find-Control 'Task tools').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $tools.Toggle()
    Wait-Until { Find-Control 'Computer Use mode' } 'mode'
    'PASS workspace mode'
    $m=Find-Control 'Computer Use mode'
    $m.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Start-Sleep -Milliseconds 400
    $items=$m.GetCurrentPattern([Windows.Automation.ItemContainerPattern]::Pattern)
    $item=$items.FindItemByProperty($null,[Windows.Automation.AutomationElement]::NameProperty,'Windows apps')
    $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $m.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse()
    if ($LiveCodexBoard) {
        & "$PSScriptRoot/windows-live-board.ps1" -Board $children[2] -Destination $children[1]
        return
    }
    Select-Fixture $children[0] 1
    Select-Fixture $children[1] 2
    function Read-Changes { [IO.File]::ReadAllText("$qa/Message.txt") }
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Focus 1 then click Send in 2'
    Press-Control Send
    Wait-Until { Find-Control 'Use up to 32 supported steps with selected windows. A transfer must come last.' } 'whole-plan rejection'
    if((Find-Control 'Run workflow') -or (Read-Changes) -ne 'Unchanged'){throw 'Partial invalid plan'}
    Set-Field 'Computer instruction' 'List controls in 1 then maximize 2 then restore 2 then focus 1'
    Press-Control Send
    Approve-Step 'Run workflow' $children[0]
    Wait-Until { Find-Control 'Workflow complete' } 'autonomous window changes'
    Remove-Item -LiteralPath "$qa/running"
    $verified=Read-Result
    foreach($effect in 'Draft','Verified maximized','Verified restored','In front'){
        if(!$verified.Contains($effect)){throw "Missing effect $effect"}
    }
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'What did you do?'
    Press-Control Send
    Wait-Until { (Read-Result) -eq $verified } 'workflow recall'
    'PASS local multi-window geometry, context and whole-plan rejection'
    Set-Field 'Computer instruction' 'List controls in FixtureMessage'
    Press-Control Send
    Approve-Step 'Run workflow' $children[1]
    Wait-Until { Find-Control 'Workflow complete' } 'named window'
    Remove-Item -LiteralPath "$qa/running"
    if (!(Read-Result).Contains('Message')) { throw 'Named target missing' }
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Do the same in the other window'
    Press-Control Send
    Approve-Step 'Run workflow' $children[0]
    Wait-Until { Find-Control 'Workflow complete' } 'cross-app follow-up'
    Remove-Item -LiteralPath "$qa/running"
    if (!(Read-Result).Contains('Draft')) { throw 'Wrong follow-up target' }
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Find control Draft across windows'
    Press-Control Send
    Approve-Step 'Run workflow' $children[0]
    Wait-Until { Find-Control 'Workflow complete' } 'adaptive control search'
    Remove-Item -LiteralPath "$qa/running"
    if (!(Read-Result).Contains('Edit · Draft') -or [DesktopFixture]::GetForegroundWindow() -ne $children[0].MainWindowHandle) { throw 'Unique control not confirmed' }
    if ((Read-Changes) -ne 'Unchanged') { throw 'Search mutated the destination' }
    'PASS named window, context follow-up and locally verified control search'
    Focus-Fixture $p
    if ($LiveCodexWorkflow) {
        Set-Field 'Computer instruction' 'Maximize window 1, restore window 1, then list controls in window 2.'
    } else {
        Set-Field 'Computer instruction' 'Arrange selected windows 1 and 2'
    }
    Press-Control 'Plan with AI'
    Wait-Until { (Find-Control 'Share instruction').Current.IsEnabled } 'AI sharing'
    Press-Control 'Share instruction'
    if ($LiveCodexWorkflow) {
        $deadline=[datetime]::UtcNow.AddSeconds(95)
        while (!(Find-Control 'Run workflow')) {
            if (Find-Control 'Cannot plan this task. Check the Codex selection and sign-in.') {throw 'Live plan rejected'}
            if ($p.HasExited -or [datetime]::UtcNow -gt $deadline) {throw 'Live plan unavailable'}
            Start-Sleep -Milliseconds 200
        }
    }
    Approve-Step 'Run workflow' $children[0]
    Wait-Until { Find-Control 'Workflow complete' } 'AI workflow'
    Remove-Item -LiteralPath "$qa/running"
    if(!(Read-Result).Contains('Message')){throw 'AI workflow failed'}
    'PASS isolated AI plan and local execution'
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Copy Draft from 1 to Message in 2'
    Press-Control Send
    Approve-Step 'Read source' $children[0]
    Approve-Step 'Inspect destination' $children[1]
    Wait-Until { Find-Control 'Approve once' } 'review'
    if ((Read-Changes) -ne 'Unchanged' -or !(Read-Result).Contains('Blue café 417')) { throw 'Review failed' }
    Approve-Step 'Approve once' $children[1]
    Wait-Until { (Read-Result).Contains('Verified Edit') } 'verified write'
    if((Read-Changes) -ne 'Unchanged|Blue café 417'){throw 'Destination mismatch'}
    'PASS two-app transfer'
    if ($LiveCodexWorkflow) { return }
    if($WpfDestination){
        foreach($row in @(@('Toggle Reviewed','Verified Toggle'),@('Select More','Verified Select'),@('Expand Colour','Verified Expand'))){
            Focus-Fixture $p
            Set-Field 'Computer instruction' $row[0]
            Press-Control Send
            Approve-Step 'Switch and inspect' $children[1]
            Approve-Step 'Approve once' $children[1]
            Wait-Until { (Read-Result).Contains($row[1]) } $row[1]
            "PASS $($row[0])"
        }
    }
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Set Message to Other'
    Press-Control Send
    Approve-Step 'Switch and inspect' $children[1]
    Wait-Until { Find-Control 'Approve once' } 'stale review'
    Set-Content "$qa/change" 'go'
    Wait-Until { (Read-Changes).EndsWith('Changed externally') } 'external edit'
    Approve-Step 'Approve once' $children[1]
    Wait-Until { Find-Control 'Effect unconfirmed. Check the app before continuing.' } 'stale refusal'
    if((Read-Changes) -ne 'Unchanged|Blue café 417|Changed externally'){throw 'Stale edit overwrote field'}
    'PASS stale state'
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Set Message to Cancelled'
    Press-Control Send
    Approve-Step 'Switch and inspect' $children[1]
    Wait-Until { (Find-Control 'Approve once').Current.IsEnabled } 'delayed provider review'
    Focus-Fixture $p
    Set-Content "$qa/delay" 'go'
    Press-Control 'Approve once'
    Wait-Until { Test-Path -LiteralPath "$qa/blocked" } 'delayed foreground window'
    Start-Sleep -Milliseconds 250
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'stop during dispatch'
    Start-Sleep -Milliseconds 2200
    if(!(Find-Control Stopped) -or (Read-Changes) -ne 'Unchanged|Blue café 417|Changed externally'){
        throw 'Cancelled dispatch changed state'
    }
    'PASS Stop during delayed provider'
    Select-Fixture $children[2] 1
    Focus-Fixture $p
    Press-Control 'Read window'
    Approve-Step 'Switch and inspect' $children[2]
    Wait-Until { (Read-Result).Contains('Blue Notebook 417') } 'painted label recognition'
    'PASS local OCR'
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Where is notebook?'
    Press-Control Send
    Approve-Step 'Switch and inspect' $children[2]
    Wait-Until { (Read-Result) -match 'Upper (left|center).*Blue Notebook 417' } 'location'
    'PASS text location'
    Focus-Fixture $p
    & "$PSScriptRoot/windows-visual-smoke.ps1" -Board $children[2]
    Focus-Fixture $p
    Press-Control 'Read window'
    Wait-Until { (Find-Control 'Switch and inspect').Current.IsEnabled } 'final review'
    if(!$children[2].CloseMainWindow() -or !$children[2].WaitForExit(3000)){throw 'Fixture still alive'}
    Press-Control 'Switch and inspect'
    Wait-Until { Find-Control 'Window changed or unavailable. Select the target again.' } 'closed target rejection'
    'PASS window loss'
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'stop'
    if(Read-Result){throw 'Retained observation'}
    Remove-Item -LiteralPath "$qa/delay"
    Select-Fixture $children[0] 1
    Select-Fixture $children[1] 2
    Focus-Fixture $p
    Press-Control 'Start on desktop'
    Wait-Until { Find-Control 'Show on desktop' } 'active workspace'
    Wait-Until { Find-FloatingComputer } 'floating workspace'
    $w = Find-FloatingComputer
    $floatingHandle = [IntPtr]$w.Current.NativeWindowHandle
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Focus one then list controls in it then focus two then list controls in it then focus one then focus two then focus one then focus two then focus one'
    $send=Find-Control Send
    $send.SetFocus()
    if(!$send.Current.HasKeyboardFocus -or [DesktopFixture]::GetForegroundWindow() -ne $floatingHandle) { throw 'Expected floating Send focus' }
    Set-Content "$qa/running" 'yes'
    [System.Windows.Forms.SendKeys]::SendWait(' ')
    Wait-Until { Find-Control 'Workflow complete' } 'direct floating workflow'
    Remove-Item -LiteralPath "$qa/running"
    $completed=Read-Result
    if (($completed -split 'In front').Count -ne 8 -or !$completed.Contains('Edit · Draft') -or !$completed.Contains('Edit · Message') -or
        [DesktopFixture]::GetForegroundWindow() -ne $children[0].MainWindowHandle) { throw 'Incomplete long workflow' }
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Focus window 2?'
    Press-Control Send
    Wait-Until { Find-Control 'Run workflow' } 'review a direct question'
    if ([DesktopFixture]::GetForegroundWindow() -ne $floatingHandle) { throw 'Question changed focus' }
    'PASS floating question requires review before switching windows'
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'floating stop'
    if(Read-Result){throw 'Retained floating result'}
    'PASS direct floating nine-step workflow and stop'
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Switch to app FixtureDraft'
    $send=Find-Control Send
    $send.SetFocus()
    if(!$send.Current.HasKeyboardFocus -or [DesktopFixture]::GetForegroundWindow() -ne $floatingHandle) {throw 'Expected floating command focus'}
    [System.Windows.Forms.SendKeys]::SendWait(' ')
    Wait-Until { Find-Control 'Workflow complete' } 'direct named app selection'
    if([DesktopFixture]::GetForegroundWindow() -ne $children[0].MainWindowHandle -or !(Read-Result).Contains('FixtureDraft')){throw 'Wrong named app'}
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'stop named app'
    'PASS direct named app selection without prior window selection'
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Switch to app FixtureDraft then list controls in it then switch to app FixtureMessage then list controls in it then go back'
    $send=Find-Control Send
    $send.SetFocus()
    if(!$send.Current.HasKeyboardFocus -or [DesktopFixture]::GetForegroundWindow() -ne $floatingHandle) {throw 'Expected multi-app command focus'}
    Set-Content "$qa/running" 'yes'
    [System.Windows.Forms.SendKeys]::SendWait(' ')
    Wait-Until { Find-Control 'Workflow complete' } 'named multi-app sequence'
    Remove-Item -LiteralPath "$qa/running"
    $completed=Read-Result
    if (($completed -split 'In front').Count -ne 4 -or !$completed.Contains('Edit · Draft') -or !$completed.Contains('Edit · Message') -or
        [DesktopFixture]::GetForegroundWindow() -ne $children[0].MainWindowHandle) {throw 'Incomplete multi-app workflow'}
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Actually, return to app FixtureMessage then list controls in it'
    $send=Find-Control Send
    $send.SetFocus()
    if(!$send.Current.HasKeyboardFocus -or [DesktopFixture]::GetForegroundWindow() -ne $floatingHandle) { throw 'Lost floating Send focus' }
    Set-Content "$qa/running" 'yes'
    [System.Windows.Forms.SendKeys]::SendWait(' ')
    Wait-Until { (Find-Control 'Workflow complete') -and [DesktopFixture]::GetForegroundWindow() -eq $children[1].MainWindowHandle } 'corrected target'
    Remove-Item -LiteralPath "$qa/running"
    $fixed=Read-Result
    if(!$fixed.Contains('Edit · Message') -or $fixed.Contains('Edit · Draft')){throw 'Stale correction target'}
    'PASS correction returned to the selected app and resolved it'
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'stop multi-app task'
    Focus-Fixture $p
    Set-Field 'Computer instruction' 'Inspect the controls in FixtureDraft, switch to FixtureMessage and inspect its controls, then return to FixtureDraft.'
    $send=Find-Control Send
    $send.SetFocus()
    if(!$send.Current.HasKeyboardFocus -or [DesktopFixture]::GetForegroundWindow() -ne $floatingHandle){throw 'Lost inspection focus'}
    Set-Content "$qa/running" 'yes'
    [System.Windows.Forms.SendKeys]::SendWait(' ')
    Wait-Until { Find-Control 'Workflow complete' } 'unpinned named inspections'
    Remove-Item -LiteralPath "$qa/running"
    $inspections=Read-Result
    if(!$inspections.Contains('Edit · Draft') -or !$inspections.Contains('Edit · Message') -or
        [DesktopFixture]::GetForegroundWindow() -ne $children[0].MainWindowHandle){throw 'Inspections did not reach both applications and return'}
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'stop inspection'
    'PASS unpinned cross-app inspection, contextual follow-up and verified return'
    'PASS named multi-app sequence, contextual inspection and return'
} finally {
    if ($p -and !$p.HasExited) {
        $p.Refresh()
        $overlay = Find-FloatingComputer
        if ($overlay) {
            $overlay.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
            Wait-Until { !(Find-FloatingComputer) } 'return to editor'
        }
    }
    foreach($child in $children){
        if(!$child.HasExited){ $null=$child.CloseMainWindow(); if(!$child.WaitForExit(5000)){throw 'Fixture did not close'} }
    }
    if((Resolve-Path -LiteralPath $qa).Path -ne $qa -or [IO.Path]::GetDirectoryName($qa) -ne $base.TrimEnd('\')){throw 'Unexpected fixture path'}
    Remove-Item -LiteralPath $qa -Recurse
}
