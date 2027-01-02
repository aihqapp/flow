using System;
using System.IO;
using System.Diagnostics;
using System.Text;
using System.Threading;
using System.Collections.Generic;
using System.Web.Script.Serialization;
using System.Windows.Threading;
using System.Speech.Synthesis;

namespace Flow {
    public static class Bridge {
        internal static string Sibling(string name) {
            var path = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, name);
            if ((File.GetAttributes(path) & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0)
                throw new IOException("Invalid Flow installation.");
            return path;
        }
        public static string Controller { get { return Sibling("flow-control.exe"); } }
        public static object Get(object dict, string key) {
            var map = dict as Dictionary<string,object>;
            object value;
            return map != null && map.TryGetValue(key, out value) ? value : null;
        }
        public static string Text(object dict, string key) { return Convert.ToString(Get(dict,key)) ?? ""; }
        public static Session Run(object request, Action<Dictionary<string,object>> onEvent, Action<string> onExit, bool singleTurn = false) {
            return new Session(request, onEvent, onExit, singleTurn);
        }
    }

    // One reader and one ordered writer. Never block the UI on a pipe.
    public sealed class Session {
        readonly Dispatcher ui = Dispatcher.CurrentDispatcher;
        readonly Queue<object> queue = new Queue<object>();
        readonly Process child = new Process();
        bool closed;
        volatile bool cancelled;
        readonly bool singleTurn;
        static JavaScriptSerializer Json() { return new JavaScriptSerializer { MaxJsonLength = 16777216 }; }
        internal Session(object request, Action<Dictionary<string,object>> onEvent, Action<string> onExit, bool singleTurn = false) {
            this.singleTurn = singleTurn;
            queue.Enqueue(request);
            ThreadPool.QueueUserWorkItem(delegate {
                string error = null;
                try {
                    child.StartInfo = new ProcessStartInfo(Bridge.Sibling("flow.exe"), "desktop") {
                        WorkingDirectory = AppDomain.CurrentDomain.BaseDirectory,
                        CreateNoWindow = true, UseShellExecute = false,
                        RedirectStandardInput = true, RedirectStandardOutput = true,
                        RedirectStandardError = true, StandardOutputEncoding = new UTF8Encoding(false,true)
                    };
                    child.Start();
                    if (cancelled && singleTurn) { Kill(); return; }
                    child.BeginErrorReadLine();
                    ThreadPool.QueueUserWorkItem(Write);
                    var json = Json();
                    string line;
                    while ((line = child.StandardOutput.ReadLine()) != null) {
                        var data = json.DeserializeObject(line) as Dictionary<string,object>;
                        if (String.IsNullOrEmpty(Bridge.Text(data,"event"))) throw new InvalidDataException();
                        ui.BeginInvoke(new Action(delegate { if (!cancelled) onEvent(data); }));
                    }
                    child.WaitForExit();
                    if (child.ExitCode != 0) error = "Flow helper stopped unexpectedly.";
                } catch (Exception) {
                    error = "Could not communicate with the bundled Flow helper.";
                    Kill();
                } finally {
                    lock (queue) { closed = true; Monitor.PulseAll(queue); }
                    child.Dispose();
                    ui.BeginInvoke(new Action(delegate { onExit(cancelled ? null : error); }));
                }
            });
        }
        void Write(object unused) {
            try {
                var json = Json();
                using (var input = new StreamWriter(child.StandardInput.BaseStream,new UTF8Encoding(false))) {
                    input.NewLine = "\n";
                    input.AutoFlush = true;
                    while (true) {
                        object next;
                        lock (queue) {
                            while (!closed && queue.Count == 0) Monitor.Wait(queue);
                            if (queue.Count == 0) return;
                            next = queue.Dequeue();
                        }
                        input.WriteLine(json.Serialize(next));
                    }
                }
            } catch (Exception) { Kill(); }
        }
        void Kill() {
            try { if (!child.HasExited) child.Kill(); }
            catch (InvalidOperationException) {}
            catch (System.ComponentModel.Win32Exception) {}
        }
        public void Send(object request) {
            lock (queue) { if (!closed) { queue.Enqueue(request); Monitor.Pulse(queue); } }
        }
        public void Finish() { Send(new {op="finish"}); }
        public void Cancel() {
            lock (queue) {
                cancelled = true;
                if (closed) return;
                queue.Clear();
                queue.Enqueue(new {op="cancel"});
                closed = true;
                Monitor.Pulse(queue);
            }
            if (singleTurn) Kill();
            else ThreadPool.QueueUserWorkItem(delegate { Thread.Sleep(5000); Kill(); });
        }
    }

    public static class Voice {
        static SpeechSynthesizer speaker;
        internal static Session WatchSpeech(Action ready, Action onset, Action<string, bool> ended) {
            bool quiet = false;
            string failure = null;
            return Bridge.Run(new {op="watchspeech"}, e => {
                switch (Bridge.Text(e,"event")) {
                    case "ready": ready(); break;
                    case "speech": onset(); break;
                    case "closed": quiet = true; break;
                    case "timeout": failure = "Speech interruption timed out."; break;
                    case "error": failure = Bridge.Text(e,"text"); break;
                }
            }, reason => ended(failure ?? reason, quiet && failure == null && reason == null));
        }
        public static Session Record(bool autoFinish, Action<string> result, Action<string> error, bool afterPlayback = false) {
            Stop();
            bool received = false;
            return Bridge.Run(new {op="record", autoFinish, afterPlayback}, e => {
                string kind = Bridge.Text(e,"event");
                if (kind == "transcript" || kind == "error" || kind == "cancelled") {
                    received = true;
                    if (kind == "transcript") result(Bridge.Text(e,"text"));
                    else error(kind == "error" ? Bridge.Text(e,"text") : "Recording cancelled.");
                }
            }, reason => { if (!received) error(reason ?? "Recording ended."); });
        }
        internal static void SelectInstalledVoice(SpeechSynthesizer speech, string name) {
            if (String.IsNullOrEmpty(name)) return;
            foreach (var installed in speech.GetInstalledVoices()) {
                if (installed.Enabled && installed.VoiceInfo.Name == name) {
                    speech.SelectVoice(name);
                    return;
                }
            }
        }
        public static void Speak(string text, Action done = null, Action<int> progress = null, string voice = null) {
            Stop();
            var ui = Dispatcher.CurrentDispatcher;
            try {
                var active = speaker = new SpeechSynthesizer();
                SelectInstalledVoice(active, voice);
                if (progress != null) active.SpeakProgress += (s,e) => {
                    int position = e.CharacterPosition;
                    ui.BeginInvoke(new Action(delegate { if (active == speaker) progress(position); }));
                };
                active.SpeakCompleted += (s,e) => ui.BeginInvoke(new Action(delegate {
                    if (active != speaker) return;
                    Stop();
                    if (e.Error != null) Kit.ShowError("Windows could not play speech.");
                    else if (done != null) done();
                }));
                active.SpeakAsync(text);
            } catch (Exception) { Stop(); Kit.ShowError("Windows speech is unavailable."); }
        }
        public static void Stop() {
            var active = speaker;
            speaker = null;
            if (active == null) return;
            try { active.SpeakAsyncCancelAll(); } finally { active.Dispose(); }
        }
        public static void Pause() { if (speaker != null) speaker.Pause(); }
        public static void Resume() { if (speaker != null) speaker.Resume(); }
    }
}
