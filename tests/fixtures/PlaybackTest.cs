using System;
using System.IO;
using System.Reflection;
using System.Diagnostics;
using System.Windows.Threading;

public class PlaybackTest : MarshalByRefObject {
    [STAThread]
    static int Main(string[] args) {
        var domain = AppDomain.CreateDomain("Flow playback test", null, new AppDomainSetup {
            ApplicationBase = args[1]
        });
        var test = (PlaybackTest)domain.CreateInstanceFromAndUnwrap(
            Assembly.GetExecutingAssembly().Location, typeof(PlaybackTest).FullName);
        return test.Run(args[0]);
    }

    public int Run(string test) {
        var asm = Assembly.LoadFile(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "FlowWorkspace.exe"));
        var type = asm.GetType("Flow.InterruptibleSpeech", true);
        var flags = BindingFlags.NonPublic | BindingFlags.Instance;
        // The warm fixture loops before the test starts. Cancel one owned
        // meter to rotate the driver queue and align the WAV's leading silence.
        using (var child = Process.Start(new ProcessStartInfo(
            Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "flow.exe"), "desktop") {
            UseShellExecute=false, CreateNoWindow=true, RedirectStandardInput=true, RedirectStandardOutput=true
        })) {
            child.StandardInput.WriteLine("{\"op\":\"watchspeech\"}");
            var ready = child.StandardOutput.ReadLineAsync();
            if (!ready.Wait(7000) || ready.Result != "{\"event\":\"ready\"}") {
                child.Kill();
                return 8;
            }
            child.StandardInput.WriteLine("{\"op\":\"cancel\"}");
            if (!child.WaitForExit(7000)) { child.Kill(); return 9; }
            if (child.ExitCode != 0 || child.StandardOutput.ReadLine() != "{\"event\":\"cancelled\"}") return 10;
        }
        var frame = new DispatcherFrame();
        string outcome = "timeout";
        bool heard = false, confirmed = false, acted = false, resumed = false;
        int probes = 0, starts = 0;
        var clock = Stopwatch.StartNew();
        var player = type.GetConstructors(flags)[0].Invoke(new object[] {
            "Flow voice test. The blue notebook is on the desk. This is the final sentence.",
            new Func<bool>(() => true),
            new Action<string>(message => {
                Console.WriteLine("{0} ms {1}",clock.ElapsedMilliseconds,message);
                if (message.StartsWith("Speaking ")) starts++;
                if (message.StartsWith("Playback paused ")) probes++;
                if (message.StartsWith("Interrupted ")) confirmed = true;
            }),
            new Action<bool>(interrupted => { outcome = interrupted ? "interrupt" : "complete"; frame.Continue = false; }),
            new Action<string>(error => { outcome = "failed"; frame.Continue = false; }),
            new Action<int>(index => { heard = true; })
        });
        var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(40) };
        timer.Tick += delegate {
            if (clock.Elapsed.TotalSeconds > 25) { frame.Continue = false; return; }
            if (heard && !acted) {
                acted = true;
                if (test == "cancel") type.GetMethod("Cancel",flags).Invoke(player,new object[] {
                    new Action(() => { outcome="cancel"; frame.Continue=false; })
                });
                if (test == "pause") type.GetMethod("Pause",flags).Invoke(player,null);
            }
            if (test == "pause" && acted && !resumed && clock.Elapsed.TotalSeconds > 2) {
                resumed = true;
                type.GetMethod("Resume",flags).Invoke(player,null);
            }
        };
        try {
            timer.Start();
            type.GetMethod("Start",flags).Invoke(player,null);
            Dispatcher.PushFrame(frame);
        } finally {
            timer.Stop();
            type.GetMethod("Cancel",flags).Invoke(player,new object[] { null });
        }
        Console.WriteLine("{0}: {1}, progress={2}, starts={3}, probes={4}, confirmed={5}",test,outcome,heard,starts,probes,confirmed);
        if (!heard) return 1;
        if (test == "interrupt") return confirmed && outcome == "interrupt" && probes == 1 ? 0 : 2;
        if (test == "cancel") return outcome == "cancel" ? 0 : 3;
        if (outcome != "complete" || confirmed) return 4;
        if (test == "echo" && (probes < 1 || starts < 2)) return 5;
        if (test == "pause" && (!resumed || starts < 2)) return 6;
        if (test == "quiet" && probes > 0) return 7;
        return 0;
    }
}
