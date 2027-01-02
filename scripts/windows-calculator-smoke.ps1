# The live test uses and clears the Calculator display on an interactive desktop.
param([switch]$Live)
$ErrorActionPreference = 'Stop'
$framework = "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319"
$refs = @('WindowsBase', 'UIAutomationClient', 'UIAutomationTypes') | ForEach-Object {
    "/r:$framework/WPF/$_.dll"
}
$source = (Resolve-Path "$PSScriptRoot/../windows/CalculatorActions.cs").Path
$run = (New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("flow-calculator-" + [guid]::NewGuid()))).FullName
try {
    @'
using System;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Threading;
using Flow;

class CalculatorSmoke
{
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [StructLayout(LayoutKind.Sequential)]
    struct InputInfo { public uint size, tick; }
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref InputInfo info);

    static uint InputTick() {
        var info = new InputInfo { size = (uint)Marshal.SizeOf(typeof(InputInfo)) };
        if (!GetLastInputInfo(ref info)) throw new Exception("Physical input check is unavailable.");
        return info.tick;
    }

    static void Expected(string display, decimal expected) {
        if (decimal.Parse(display, NumberStyles.Number, CultureInfo.CurrentCulture) != expected)
            throw new Exception("Unexpected verified display value.");
    }

    [MTAThread] static void Main(string[] args) {
        foreach (var expression in new[] {"125 \u00D7 8", "13 plus 17", "20 divided by 4", "1 / 8", "0 / 3", "0 \u00D7 0", "9 - 13"})
            if (!CalculatorActions.CanParse(expression)) throw new Exception("Supported calculation rejected.");
        foreach (var expression in new[] {"8 / 0", "0 / 0", "1 / 3", "999999 / 32768", "125 \u00D7 8 + 7", "8 exp 2", "125 8", "9 - 13 in Notes"})
            if (CalculatorActions.CanParse(expression)) throw new Exception("Unsupported calculation accepted.");
        bool refused = false;
        try {
            CalculatorActions.Run(IntPtr.Zero, "1 / 3", () => {
                throw new Exception("Invalid division reached the Calculator.");
            });
        } catch (InvalidOperationException) { refused = true; }
        if (!refused) throw new Exception("Inexact division was accepted.");
        if (args.Length == 0) {
            Console.WriteLine("Calculator expression checks passed.");
            return;
        }
        var foreground = GetForegroundWindow();
        Console.WriteLine("Activate Windows Calculator in Standard mode within 15 seconds, then leave it untouched.");
        IntPtr candidate = IntPtr.Zero;
        int stable = 0;
        for (int i = 0; i < 150 && stable < 8; i++) {
            Thread.Sleep(100);
            var window = GetForegroundWindow();
            stable = window != foreground && window != IntPtr.Zero && window == candidate ? stable + 1 : 0;
            candidate = window;
        }
        if (stable < 8) throw new Exception("No Calculator foreground window selected.");
        uint input = InputTick();
        Func<bool> cancelled = () => input != InputTick();
        bool rejected = false;
        try { CalculatorActions.Run(candidate, "125 \u00D7 8", () => true); }
        catch (OperationCanceledException) { rejected = true; }
        if (!rejected) throw new Exception("Cancelled calculation was accepted.");
        Expected(CalculatorActions.Run(candidate, "125 \u00D7 8", cancelled), 1000);
        Expected(CalculatorActions.Run(candidate, null, cancelled), 0);
        Expected(CalculatorActions.Run(candidate, "13 plus 17", cancelled), 30);
        Expected(CalculatorActions.Run(candidate, null, cancelled), 0);
        Console.WriteLine("Verified Windows Calculator: 125 \u00D7 8, clear, 13 + 17, clear.");
    }
}
'@ | Set-Content -Encoding utf8 "$run/CalculatorSmoke.cs"
    $fixture = (Resolve-Path "$run/CalculatorSmoke.cs").Path
    $binary = Join-Path $run 'CalculatorSmoke.exe'
    & "$framework/csc.exe" /nologo "/out:$binary" @refs $source $fixture
    if ($LASTEXITCODE) { throw 'Calculator smoke compilation failed.' }
    if ($Live) {
        & "$run/CalculatorSmoke.exe" live
    } else {
        & "$run/CalculatorSmoke.exe"
    }
    if ($LASTEXITCODE) { throw 'Calculator smoke failed.' }
} finally {
    Remove-Item -LiteralPath "$run/CalculatorSmoke.cs", "$run/CalculatorSmoke.exe" -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $run -ErrorAction SilentlyContinue
}
