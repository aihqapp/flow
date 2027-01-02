using System;
using System.Collections.Generic;
using System.Speech.Synthesis;
using System.Windows.Threading;

namespace Flow {
    // One explicitly consented read-aloud turn. Keep recognition and the meter
    // mutually exclusive. Every callback runs on the owning UI dispatcher.
    internal sealed class InterruptibleSpeech {
        readonly Dispatcher ui = Dispatcher.CurrentDispatcher;
        readonly string text;
        internal string VoiceName { private get; set; }
        readonly Func<bool> allowed;
        readonly Action<string> status, failed;
        readonly Action<bool> done;
        readonly Action<int> progress;
        SpeechSynthesizer voice;
        Session meter;
        Action released;
        bool stopped, paused, retiring, ready, probing, confirmed, quiet;
        int? echoFloor;

        internal InterruptibleSpeech(string text, Func<bool> allowed, Action<string> status,
            Action<bool> done, Action<string> failed, Action<int> progress) {
            this.text = text;
            this.allowed = allowed;
            this.status = status;
            this.done = done;
            this.failed = failed;
            this.progress = progress;
        }

        internal void Start() {
            if (stopped || paused || meter != null) return;
            if (!allowed()) { Fail(); return; }
            ready = probing = confirmed = quiet = false;
            status("Starting microphone for playback interruption…");
            meter = Bridge.Run(new { op = "watchplayback", echoFloorDb = echoFloor }, Event, Exited);
        }

        void Event(Dictionary<string,object> e) {
            if (stopped || retiring) return;
            if (!allowed()) { Fail(); return; }
            switch (Bridge.Text(e, "event")) {
                case "ready":
                    if (ready) { Fail(); return; }
                    ready = true;
                    Play();
                    break;
                case "speech":
                    if (!ready || probing || voice == null) { Fail(); return; }
                    // Only acknowledge the probe after pausing our own output.
                    probing = true;
                    try { voice.Pause(); }
                    catch (Exception) { Fail(); return; }
                    meter.Send(new { op = "paused" });
                    status("Playback paused · Checking for speech");
                    break;
                case "confirmed":
                    if (!probing) { Fail(); return; }
                    confirmed = true;
                    StopVoice();
                    status("Interrupted · Waiting for a pause");
                    break;
                case "closed":
                    quiet = probing;
                    object floor = Bridge.Get(e, "echoFloorDb");
                    if (!confirmed && floor is int)
                        echoFloor = Math.Max(echoFloor ?? -54, Math.Min(-24, (int)floor));
                    break;
                default:
                    Fail();
                    break;
            }
        }

        void Play() {
            status("Speaking · Microphone on · Speak to interrupt");
            try {
                if (voice != null) { voice.Resume(); return; }
                var active = voice = new SpeechSynthesizer();
                Voice.SelectInstalledVoice(active, VoiceName);
                if (progress != null) active.SpeakProgress += (s,e) => {
                    int position = e.CharacterPosition;
                    ui.BeginInvoke(new Action(delegate {
                        if (voice == active && !paused && !probing) progress(position);
                    }));
                };
                active.SpeakCompleted += (s,e) => ui.BeginInvoke(new Action(delegate {
                    if (voice != active) return;
                    if (e.Error != null || e.Cancelled) { Fail(); return; }
                    StopVoice();
                    // A pending acoustic decision must finish even if the
                    // synthesizer completed on the same dispatcher turn.
                    if (!probing) Cancel(() => done(false));
                }));
                active.SpeakAsync(text);
            } catch (Exception) { Fail(); }
        }

        void Exited(string error) {
            meter = null;
            if (stopped) {
                var next = released;
                released = null;
                if (next != null) next();
                return;
            }
            if (retiring) {
                retiring = false;
                if (!paused) Start();
                return;
            }
            if (error != null || !quiet || !allowed()) { Fail(); return; }
            if (paused && confirmed) { status("Paused · Microphone off"); return; }
            if (confirmed || voice == null) {
                stopped = true;
                done(confirmed);
            } else {
                // Sound ceased with playback. Re-arm before continuing the
                // same utterance, using this turn's echo estimate only.
                Start();
            }
        }

        void StopVoice() {
            var active = voice;
            voice = null;
            if (active == null) return;
            try { active.SpeakAsyncCancelAll(); }
            catch (InvalidOperationException) {}
            finally { active.Dispose(); }
        }

        void Fail() {
            Cancel(() => failed("Playback stopped. Check the microphone and Windows speech, then try again."));
        }

        internal void Cancel(Action afterRelease = null) {
            stopped = true;
            released = afterRelease;
            StopVoice();
            if (meter != null) meter.Cancel();
            else {
                released = null;
                if (afterRelease != null) afterRelease();
            }
        }

        internal void Pause() {
            if (paused || stopped) return;
            paused = true;
            if (confirmed) {
                status("Paused · Waiting for the meter to close");
                return;
            }
            if (voice != null && !probing) {
                try { voice.Pause(); }
                catch (Exception) { Fail(); return; }
            }
            if (meter != null) { retiring = true; meter.Cancel(); }
            status("Paused · Microphone off");
        }

        internal void Resume() {
            if (!paused || stopped) return;
            paused = false;
            if (confirmed) {
                if (meter == null) {
                    if (!allowed() || !quiet) { Fail(); return; }
                    stopped = true;
                    done(true);
                }
                return;
            }
            if (!retiring) Start();
        }
    }
}
