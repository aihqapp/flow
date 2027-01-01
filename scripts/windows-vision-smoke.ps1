# Windows PowerShell -STA. Only read the foreground test form launched here.
param([Parameter(Mandatory)][string]$Layout)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class VisionFixture {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
}
'@
$asm = [Reflection.Assembly]::LoadFile((Resolve-Path "$Layout/FlowWorkspace.exe").Path)
$reader = $asm.GetType('Flow.WindowVision',$true).GetMethod('Read',[Reflection.BindingFlags]'Static,NonPublic')
$dir = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("Flow OCR " + [Guid]::NewGuid()))
$fixture = Join-Path $dir.FullName 'Form.exe'
$source = Join-Path $dir.FullName 'Form.cs'
try {
    @'
using System;
using System.Drawing;
using System.Windows.Forms;
class Fixture {
    [STAThread] static void Main(string[] args) {
        var window = new Form {
            Text = "Flow OCR fixture", ClientSize = new Size(680,240),
            StartPosition = FormStartPosition.CenterScreen, BackColor = Color.White
        };
        var button = new Button { Text="Next", Left=10, Top=180 };
        window.Controls.Add(button);
        var field = new TextBox { Left=10, Top=120, UseSystemPasswordChar=true };
        bool sensitive = false;
        button.Click += delegate {
            if (!sensitive) {
                sensitive=true;
                button.Text="Static";
                window.Refresh();
            } else if (field.Parent == null) {
                window.Controls.Add(field);
                button.Text = "Password";
            } else {
                field.UseSystemPasswordChar = false;
                button.Text = "Edit";
            }
        };
        window.Paint += delegate(object sender, PaintEventArgs e) {
            using (var font = new Font("Arial",26))
                e.Graphics.DrawString(sensitive && field.Parent == null ? "Password" : "Blue Notebook 417",font,Brushes.Black,25,24);
        };
        window.Shown += delegate { window.Activate(); };
        Application.Run(window);
    }
}
'@ | Set-Content -LiteralPath $source -Encoding UTF8
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$fixture" $source
    if ($LASTEXITCODE) { throw 'OCR fixture compilation failed' }
    function Assert-Refusal([IntPtr]$Handle) {
        try {
            $null = $reader.Invoke($null,@($Handle))
            throw 'Unsafe target accepted'
        } catch {
            if ($_.Exception.GetBaseException().GetType().FullName -ne 'Flow.WindowVision+Refused') { throw }
        }
    }

    $p = Start-Process -FilePath $fixture -PassThru
    try {
        if (!$p.WaitForInputIdle(10000)) { throw 'OCR fixture failed to open' }
        Start-Sleep -Milliseconds 600
        $p.Refresh()
        $hwnd = $p.MainWindowHandle
        if (!$hwnd.ToInt64()) { throw 'Missing fixture window' }
        $null = [VisionFixture]::SetForegroundWindow($hwnd)
        $deadline = [DateTime]::UtcNow.AddSeconds(25)
        while ([VisionFixture]::GetForegroundWindow() -ne $hwnd) {
            if ([DateTime]::UtcNow -gt $deadline) { throw 'Focus the Flow OCR fixture window' }
            Start-Sleep -Milliseconds 100
        }
        $report = $reader.Invoke($null,@($hwnd))
        if ($report -notmatch '\[\d+, \d+ . \d+ . \d+\]  Blue Notebook 417') { throw 'Missing OCR or layout' }
        $window = [Windows.Automation.AutomationElement]::FromHandle($hwnd)
        $name = 'Next'
        foreach ($next in 'Static','Password','Edit') {
            $filter = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$name)
            $button = $window.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)
            if ($button.Current.ProcessId -ne $p.Id) { throw 'Wrong fixture' }
            $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            $deadline = [DateTime]::UtcNow.AddSeconds(5)
            while ($button.Current.Name -ne $next) {
                if ([DateTime]::UtcNow -gt $deadline) { throw 'Fixture failed to change controls' }
                Start-Sleep -Milliseconds 100
            }
            if ([VisionFixture]::GetForegroundWindow() -ne $hwnd) { throw 'Lost test form' }
            Assert-Refusal $hwnd
            $name = $next
        }
    } finally {
        if (!$p.HasExited) {
            $null = $p.CloseMainWindow()
            if (!$p.WaitForExit(5000)) { throw 'Fixture still running' }
        }
    }
    Assert-Refusal $hwnd
    'PASS window OCR, line layout, password, edit and closed-window guards'
} finally {
    foreach ($path in $source,$fixture) {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    Remove-Item -LiteralPath $dir.FullName
}
