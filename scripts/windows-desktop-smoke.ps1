# Run in a fresh PowerShell process. Target only the bundled workspace launched here.
param([Parameter(Mandatory)][string]$Layout,[switch]$WpfDestination)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$bin = (Resolve-Path -LiteralPath $Layout).Path
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$qa = Join-Path $base ("Flow café " + [guid]::NewGuid())
$p = $null
function Wait-Until($Condition,$Label) {
    $deadline = [datetime]::UtcNow.AddSeconds(14)
    while (!( & $Condition )) {
        if ($p.HasExited -or [datetime]::UtcNow -gt $deadline) { throw "Failed waiting for $Label" }
        Start-Sleep -Milliseconds 100
    }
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
    if ($child.HasExited -or $child.MainWindowHandle -eq 0) {throw 'Lost fixture'}
    $null=[DesktopFixture]::SetForegroundWindow($child.MainWindowHandle)
    Wait-Until { [DesktopFixture]::GetForegroundWindow() -eq $child.MainWindowHandle } "foreground $($child.ProcessName)"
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
    Press-Control $label
    Wait-Until { [DesktopFixture]::GetForegroundWindow() -eq $child.MainWindowHandle } "switch to $($child.ProcessName)"
}
function Read-Result {
    (Find-Control 'Computer Use results and action review').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
}
try{
    $null=New-Item -ItemType Directory -Path $qa
    $env:FLOW_DATA_DIR="$qa\data"
    $env:FLOW_ENGINE_DIR="$qa\engine"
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
    $p=Start-Process -FilePath "$bin/FlowWorkspace.exe" -ArgumentList computer -PassThru
    $children+=$p
    foreach($child in $children){ Wait-Until { $child.Refresh(); $child.MainWindowHandle -ne 0 } $child.ProcessName }
    $w=[Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    Wait-Until { Find-Control 'Computer Use mode' } 'mode'
    $m=Find-Control 'Computer Use mode'
    $m.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Start-Sleep -Milliseconds 400
    $items=$m.GetCurrentPattern([Windows.Automation.ItemContainerPattern]::Pattern)
    $item=$items.FindItemByProperty($null,[Windows.Automation.AutomationElement]::NameProperty,'Windows apps · local')
    $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $m.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse()
    Select-Fixture $children[0] 1
    Select-Fixture $children[1] 2
    function Read-Changes { [IO.File]::ReadAllText("$qa/Message.txt") }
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
    Press-Control 'Read window'
    Wait-Until { (Find-Control 'Switch and inspect').Current.IsEnabled } 'final review'
    if(!$children[2].CloseMainWindow() -or !$children[2].WaitForExit(3000)){throw 'Fixture still alive'}
    Press-Control 'Switch and inspect'
    Wait-Until { Find-Control 'Window changed or unavailable. Select the target again.' } 'closed target rejection'
    'PASS window loss'
    Press-Control Stop
    Wait-Until { Find-Control Stopped } 'stop'
    if(Read-Result){throw 'Retained observation'}
} finally {
    foreach($child in $children){
        if(!$child.HasExited){ $null=$child.CloseMainWindow(); if(!$child.WaitForExit(5000)){throw 'Fixture did not close'} }
    }
    if((Resolve-Path -LiteralPath $qa).Path -ne $qa -or [IO.Path]::GetDirectoryName($qa) -ne $base.TrimEnd('\')){throw 'Unexpected fixture path'}
    Remove-Item -LiteralPath $qa -Recurse
}
