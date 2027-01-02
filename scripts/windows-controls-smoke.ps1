# Native controls require an interactive, unelevated Windows desktop.
$ErrorActionPreference='Stop'
$framework="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
$refs=@("WindowsBase","UIAutomationClient","UIAutomationTypes")|ForEach-Object{"/r:$framework/WPF/$_.dll"}
$root=(New-Item -ItemType Directory -Path "$PSScriptRoot/../target/uia-test" -Force).FullName
$run=(New-Item -ItemType Directory -Path (Join-Path $root ([guid]::NewGuid()))).FullName
try {
@'
using System;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using Flow;

class Fixture {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    const string Caption = "Flow controls fixture";
    static bool InFront() { return h != IntPtr.Zero && GetAncestor(GetForegroundWindow(), 2) == h; }
    static IntPtr h;
    static NativeControl Get(string name) { return NativeControls.List(h, () => true).Single(c => c.Label == name); }
    static void MustReject(Action action) {
        try { action(); } catch (InvalidOperationException) { return; }
        throw new Exception("Expected rejection.");
    }
    static void Verified(string name, string value = "") {
        string result = NativeControls.Apply(h, Get(name), value, () => true);
        if (!result.StartsWith("Verified ")) throw new Exception(name + ": " + result);
    }
    [STAThread] static void Main(string[] args) {
        if (args.Length > 0) {
            var form = new Form { Text=Caption, Height=380, Width=410, TopMost=true };
            // Request activation once from the UI thread after showing the form.
            // A background test runner cannot grant itself foreground rights.
            form.Shown += delegate { form.Activate(); };
            form.Controls.Add(new Label { Left=10, Top=302, Width=365, Height=36,
                Text="If inactive, click this title bar once to start. Leave the controls untouched." });
            var edit = new TextBox { Left=10, Top=10, Width=250, AccessibleName="Draft" };
            var check = new CheckBox { Left=10, Top=60, Text="Enabled" };
            var list = new ListBox { Left=10, Top=100, Width=180, Height=80 };
            list.Items.AddRange(new string[]{"Red", "Green"});
            var disabled = new Button { Left=240, Top=100, Enabled=false, Text="Disabled" };
            var duplicate = new Button { Left=240, Top=130, Text="Repeated" };
            var another = new Button { Left=240, Top=160, Text="Repeated" };
            var action = new Button { Left=10, Top=210, Text="Mark" };
            var secret = new TextBox { Left=10, Top=260, UseSystemPasswordChar=true, Visible=false };
            var protect = new Button { Left=180, Top=210, Text="Guard" };
            protect.Click += delegate { secret.Visible = true; };
            int count=0;
            action.Click += delegate { edit.Text = "Press " + (++count); };
            form.Controls.AddRange(new Control[] {edit, check, list, action, secret, protect, disabled, duplicate, another});
            Application.ThreadException += (o,e) => { Console.WriteLine(e.Exception); Environment.Exit(1); };
            Application.Run(form);
            return;
        }
        var app = Process.Start(Application.ExecutablePath, "fixture");
        try {

            for (int i=0; i<50 && h==IntPtr.Zero; i++) {
                Thread.Sleep(100);
                app.Refresh();
                if (app.HasExited) throw new Exception("Fixture exited before showing its window");
                if (app.MainWindowTitle == Caption) h=app.MainWindowHandle;
            }
            if (h==IntPtr.Zero) throw new Exception("Fixture unavailable");
            if (!InFront()) Console.WriteLine("Click the Flow controls fixture title bar once within 30 seconds.");
            for(int i=0; i<300 && !InFront() && !app.HasExited;i++) Thread.Sleep(100);
            Thread.Sleep(70);
            if (app.HasExited || !InFront()) throw new Exception("Fixture did not retain foreground. Rerun on an unlocked, interactive desktop and activate the fixture.");
            MustReject(() => NativeControls.List(IntPtr.Zero, () => true));
            if (NativeControls.List(h, () => true).Any(item => item.Label == "Disabled" || item.Label == "Repeated"))
                throw new Exception("Disabled or ambiguous control exposed");
            Verified("Enabled");
            Verified("Green");
            var stale = Get("Draft");
            var oldButton = Get("Mark");
            Verified("Draft", "Blue café 417");
            MustReject(() => NativeControls.Apply(h, oldButton, "", () => true));
            int visits=0;
            MustReject(() => NativeControls.List(h, () => ++visits < 4));
            MustReject(() => NativeControls.Apply(h, stale, "Overwrite", () => true));
            MustReject(() => NativeControls.Apply(h, Get("Draft"), "password: dummy", () => true));
            int guards=0;
            MustReject(() => NativeControls.Apply(h, Get("Draft"), "Cancelled", () => ++guards==1));
            if (NativeControls.Read(h, Get("Draft"), () => true) != "Blue café 417") throw new Exception("Unexpected write");

            var click = Get("Mark");
            NativeControls.Apply(h, click, "", () => true);
            MustReject(() => NativeControls.Apply(h, click, "", () => true));
            Thread.Sleep(250);
            if (NativeControls.Read(h, Get("Draft"), () => true) != "Press 1") throw new Exception("Unexpected press count");
            NativeControls.Apply(h, Get("Guard"), "", () => true);
            Thread.Sleep(250);
            MustReject(() => NativeControls.List(h, () => true));
            Console.WriteLine("PASS scoped controls, edit, read, toggle, select, cancellation, stale state, replay and password rejection");
        } catch (Exception ex) {Console.Error.WriteLine(ex); Environment.ExitCode=1;} finally {
            if (!app.HasExited) {
                app.CloseMainWindow();
                if (!app.WaitForExit(5000)) { app.Kill(); app.WaitForExit(); }
            }
            app.Dispose();
        }
    }
}
'@ | Set-Content -LiteralPath "$run\Fixture.cs" -Encoding utf8
& "$framework/csc.exe" /nologo /langversion:5 /debug /codepage:65001 @refs /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$run\Fixture.exe" "$PSScriptRoot\..\windows\NativeControls.cs" "$run\Fixture.cs"
if ($LASTEXITCODE) { throw 'Compilation failed' }
& "$run\Fixture.exe"
if ($LASTEXITCODE) { throw 'Control fixture failed' }
} finally {
    if ((Resolve-Path -LiteralPath $run).Path -ne $run -or [IO.Path]::GetDirectoryName($run) -ne $root) { throw 'Unexpected test folder' }
    Remove-Item -LiteralPath $run -Recurse
}
