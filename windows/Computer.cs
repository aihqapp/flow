using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;

namespace Flow
{
    // Never enumerate, activate or inject input into other windows. The helper
    // independently verifies the foreground window, process and controls.
    internal sealed class ComputerTarget
    {
        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
        [DllImport("kernel32.dll")] static extern uint GetCurrentProcessId();
        IntPtr window;
        public uint Pid { get; private set; }
        public bool IsWorkspace() {
            uint process;
            return GetWindowThreadProcessId(GetForegroundWindow(),out process) != 0 && process == GetCurrentProcessId();
        }
        public bool Check()
        {
            IntPtr foreground = GetForegroundWindow();
            uint process;
            if (foreground == IntPtr.Zero || GetWindowThreadProcessId(foreground, out process) == 0 ||
                process == 0 || process == GetCurrentProcessId()) return false;
            if (window != IntPtr.Zero) return foreground == window && process == Pid;
            window = foreground;
            Pid = process;
            return true;
        }
    }

    public sealed partial class ComputerPane : Grid
    {
        enum Stage { Idle, Working, Consent, Review, Question, Paused }
        readonly DockPanel panel = new DockPanel();
        readonly ComboBox mode = new ComboBox { MinWidth = 175, Padding = new Thickness(7, 4, 7, 4) };
        readonly TextBlock status = Kit.Label("", 14, true);
        readonly TextBlock guide = Kit.Label("", 13);
        readonly TextBlock shortcut = Kit.Label("", 13, true);
        readonly TextBlock interruptionStatus = Kit.Label("", 13, true);
        public void ShowShortcut(bool armed)
        {
            shortcut.Text = armed ? "Stop anywhere · Ctrl+Shift+F11" : "Global stop unavailable · Use Stop or focus Flow and press Esc";
        }
        public void EmergencyStop() { Cancel(); }
        readonly TextBox response = new TextBox {
            IsReadOnly = true, TextWrapping = TextWrapping.Wrap, BorderThickness = new Thickness(0),
            FontSize = 15, Padding = new Thickness(0), VerticalScrollBarVisibility = ScrollBarVisibility.Auto
        };
        readonly TextBox input = new TextBox {
            AcceptsReturn = true, VerticalContentAlignment = VerticalAlignment.Top,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto, TextWrapping = TextWrapping.Wrap
        };
        readonly CheckBox pin = Option("Pin");
        readonly CheckBox handsFree = Option("Hands-free");
        readonly CheckBox read = Option("Read aloud");
        readonly WrapPanel decisions = new WrapPanel();
        readonly Button start, speak, submit, stop;
        Window floating;
        Session helper, recording, speechWatch;
        bool watchingSpeech, speechWatchReady, waitingForQuiet;
        uint? correctionInput;
        Action afterSpeechWatch;
        ComputerTarget target;
        Stage stage;
        string token, goal, controller;
        int turn, audio;
        bool voiceConsent;
        volatile bool locked;

        bool VisibleSession()
        {
            var window = Window.GetWindow(panel);
            var workspace = Window.GetWindow(this);
            return (workspace == null || workspace.WindowState != WindowState.Minimized) &&
                !locked && panel.IsVisible && window != null && window.WindowState != WindowState.Minimized;
        }

        public void SessionChanged(bool unavailable)
        {
            locked = unavailable;
            if (unavailable) Dispatcher.BeginInvoke(new Action(Cancel));
        }

        public void VisibilityChanged()
        {
            if (VisibleSession()) return;
            if (Apps && !movingPanel) { Cancel(); return; }
            voiceConsent = false;
            handsFree.IsChecked = false;
            Silence();
        }
        bool speaking;
        InterruptibleSpeech replyPlayback;
        bool Native { get { return mode.SelectedIndex == 1; } }

        static CheckBox Option(string title)
        {
            return new CheckBox { Content = title, VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(8, 6, 6, 6) };
        }

        void Add(UIElement item, Dock side)
        {
            DockPanel.SetDock(item, side);
            panel.Children.Add(item);
        }

        public ComputerPane()
        {
            start = Kit.Btn("Start on desktop", Float, true);
            stop = Kit.Btn("Stop", Cancel);
            pin.IsChecked = Kit.Load("computerPin") != "off";
            RoutedEventHandler changePin = delegate {
                bool on = pin.IsChecked == true;
                if (floating != null) floating.Topmost = on;
                Kit.Save("computerPin", on ? "on" : "off");
            };
            pin.Checked += changePin;
            pin.Unchecked += changePin;
            mode.Items.Add("Browser · offline");
            mode.Items.Add("Windows buttons");
            mode.Items.Add("Browser · AI planner");
            mode.Items.Add("Windows apps");
            AutomationProperties.SetName(mode, "Computer Use mode");
            mode.SelectedIndex = 0;
            mode.SelectionChanged += delegate { input.Clear(); Instructions(); };
            speak = Kit.Btn("Talk", delegate {
                if (CanInterrupt()) InterruptWorkflow();
                else Talk(false);
            });
            submit = Kit.Btn("Send", SendInput, true);
            read.Unchecked += delegate {
                if (!speaking) return;
                if (replyPlayback != null) EndPlayback(() => ListenAgain(true));
                else { Silence(); ListenAgain(true); }
            };
            panel.IsVisibleChanged += delegate { VisibilityChanged(); };
            handsFree.Checked += delegate {
                var owner = Window.GetWindow(panel);
                if (recording != null || !VisibleSession() ||
                    MessageBox.Show(owner, "Flow will keep listening between turns, including when another app is in front. " +
                        "Speech is automatically submitted as instructions or answers. In AI browser mode your selected planner can receive these words. " +
                        "Flow monitors local microphone levels during replies. Keep speaking briefly after playback pauses to interrupt. " +
                        "Echo or short sounds can briefly pause playback. " +
                        "During a floating Windows apps workflow, Flow uses local microphone levels to stop work when you start speaking. " +
                        "Flow discards the interruption. After a short silence it listens automatically for a fresh correction. " +
                        "Wait for Listening before speaking again. If the microphone becomes unavailable the workflow stops. " +
                        "Stop, minimize or uncheck Hands-free to end listening.", "Enable hands-free Computer Use?",
                        MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes ||
                    !VisibleSession() || handsFree.IsChecked != true) {
                    handsFree.IsChecked = false;
                    return;
                }
                voiceConsent = true;
                ListenAgain(false);
            };
            handsFree.Unchecked += delegate {
                afterSpeechWatch = null;
                voiceConsent = false;
                if (watchingSpeech && CanInterrupt()) InterruptWorkflow();
                else StopSpeechWatch();
                if (recording != null || replyPlayback != null) Silence();
            };
            input.TextChanged += delegate {
                // A typed correction takes ownership of the draft. Invalidate
                // the audio callback before it can append or submit anything.
                if (draftControl != null && input.Text != "Click " + draftControl.Label) {
                    draftControl = null;
                    draftWindow = null;
                }
                if (input.Text.Length != 0 && (speaking || replyPlayback != null || watchingSpeech || waitingForQuiet || afterSpeechWatch != null ||
                    (voiceConsent && recording != null)))
                    Silence();
            };
            input.PreviewKeyDown += (s, e) => {
                if (e.Key == Key.Enter && Keyboard.Modifiers == ModifierKeys.None) {
                    e.Handled = true;
                    SendInput();
                }
            };
            BuildPresentation();
            panel.PreviewKeyDown += (s, e) => {
                if (e.Key == Key.Escape) { e.Handled = true; Cancel(); }
            };
            Instructions();
        }

        void Instructions()
        {
            Silence();
            handsFree.IsChecked = false;
            guide.Text = Native
                ? "Use a window containing only standard Win32 buttons. Try “Click Blue then press Green”. Switch to it within three seconds of sending and again after approval."
                : Apps ? "On the floating desktop try “Open Calculator and compute 125 × 8”, “Open Notes” (Notepad), then “Where do I create a new note?” Or add windows and say “List controls in 1”. Plan with AI shares just your instruction."
                : mode.SelectedIndex == 0
                ? "Use a temporary browser without an AI planner. Try “Open https://example.org then read page”. Follow up with “Show controls”, “Undo last” or “Redo”."
                : "Plan in a temporary browser with your configured CLI. Review the destination before sharing the request and page observations.";
            response.Clear();
            ClearDesktop();
            ClearRequest();
            UpdatePresentation();
            Change(Stage.Idle, "Ready for a reviewed task");
        }

        void OpenPractice()
        {
            if (!VisibleSession() || stage != Stage.Idle || recording != null) return;
            try {
                var launch = new System.Diagnostics.ProcessStartInfo(
                    System.Reflection.Assembly.GetExecutingAssembly().Location, "practice") { UseShellExecute = false };
                using (var child = System.Diagnostics.Process.Start(launch)) {
                    if (child == null) throw new InvalidOperationException();
                }
            } catch (System.ComponentModel.Win32Exception) {
                status.Text = "Could not open Flow Practice.";
                return;
            } catch (InvalidOperationException) {
                status.Text = "Could not open Flow Practice.";
                return;
            }
            mode.SelectedIndex = 1;
            editor = true;
            compact = false;
            status.Text = "Try “Click Blue then press Green” in Flow Practice.";
            UpdatePresentation();
        }

        public bool IsFloating { get { return floating != null; } }
        public void Float()
        {
            if (floating != null) { floating.Activate(); return; }
            movingPanel = true;
            var workspace = Window.GetWindow(this);
            Children.Remove(surface);
            Children.Add(activeWorkspace);
            Rect work = SystemParameters.WorkArea;
            floating = new Window {
                Title = "Flow · Computer Use · Reviewed tasks", Content = surface,
                Background = Brushes.Transparent, WindowStyle = WindowStyle.None,
                AllowsTransparency = true, ResizeMode = ResizeMode.NoResize,
                SizeToContent = SizeToContent.WidthAndHeight, MaxHeight = Math.Max(1, work.Height - 42),
                Left = Math.Max(work.Left, work.Left + (work.Width - 380) / 2), Top = work.Top + 42,
                Topmost = pin.IsChecked == true, ShowActivated = false,
                FontFamily = new FontFamily("Segoe UI"), FontSize = 14
            };
            toolsOpen.IsChecked = false;
            compact = false;
            UpdatePresentation();
            floating.StateChanged += delegate { VisibilityChanged(); };
            floating.Closed += delegate {
                floating.Content = null;
                floating = null;
                compact = false;
                toolsOpen.IsChecked = Apps;
                Children.Remove(activeWorkspace);
                Children.Add(surface);
                UpdatePresentation();
                if (workspace != null && workspace.IsLoaded) workspace.Show();
                Cancel();
            };
            floating.Show();
            movingPanel = false;
        }

        public void Stop()
        {
            if (floating != null) floating.Close();
            else Cancel();
        }

        void Change(Stage next, string message)
        {
            if (next != Stage.Working) {
                afterSpeechWatch = null;
                StopSpeechWatch();
            }
            stage = next;
            status.Text = message;
            decisions.Children.Clear();
            bool editable = next == Stage.Idle || next == Stage.Question || next == Stage.Paused;
            mode.IsEnabled = next == Stage.Idle && recording == null;
            desktopBar.IsEnabled = mode.IsEnabled;
            input.IsEnabled = submit.IsEnabled = editable && recording == null;
            speak.IsEnabled = editable || CanInterrupt();
            speak.Content = CanInterrupt() ? "Interrupt" : recording == null ? "Talk" : "Finish voice";
            submit.Content = next == Stage.Paused ? "Replan" : "Send";
            UpdatePresentation();
        }

        void EndPlayback(Action resume = null, string pendingDraft = null)
        {
            int stamp = ++audio;
            var current = replyPlayback;
            speaking = false;
            interruptionStatus.Text = "";
            speak.Content = "Talk";
            current.Cancel(delegate {
                if (current != replyPlayback) return;
                replyPlayback = null;
                if (stamp != audio || resume == null || !VisibleSession()) return;
                if (pendingDraft != null) {
                    if (input.Text == pendingDraft) resume();
                } else if (voiceConsent && handsFree.IsChecked == true && input.Text.Length == 0) resume();
            });
        }

        void Silence()
        {
            audio++;
            afterSpeechWatch = null;
            StopSpeechWatch();
            if (replyPlayback != null) EndPlayback();
            else if (speaking) { Voice.Stop(); speak.Content = "Talk"; }
            speaking = false;
            if (recording != null) {
                recording.Cancel();
                RestoreInput();
            }
        }

        bool CanInterrupt()
        {
            return Apps && IsFloating && stage == Stage.Working;
        }

        bool SpeechWatchAllowed(bool visible)
        {
            return visible && CanInterrupt() && voiceConsent && handsFree.IsChecked == true &&
                !speaking && recording == null && input.Text.Length == 0;
        }

        void RunWithSpeechInterruption(Action run)
        {
            if (!voiceConsent || handsFree.IsChecked != true) { run(); return; }
            if (!VisibleSession() || speaking || recording != null || input.Text.Length != 0) {
                DesktopEnd("Finish the current input before starting this workflow.");
                return;
            }
            Change(Stage.Working, "Preparing workflow…");
            if (speechWatch != null) { DesktopEnd("Microphone is closing. Send the instruction again."); return; }
            correctionInput = DesktopWindow.LastInput();
            watchingSpeech = true;
            interruptionStatus.Text = "Starting microphone for speech interruption…";
            speechWatch = Voice.WatchSpeech(delegate {
                if (!watchingSpeech || speechWatchReady || !SpeechWatchAllowed(VisibleSession())) return;
                speechWatchReady = true;
                interruptionStatus.Text = "Microphone on · Speak to interrupt";
                run();
            }, delegate {
                if (watchingSpeech && speechWatchReady && SpeechWatchAllowed(VisibleSession()))
                    InterruptWorkflow(true);
            }, (failure, quiet) => {
                speechWatch = null;
                if (waitingForQuiet) {
                    CompleteInterruption(quiet, VisibleSession(), DesktopWindow.LastInput());
                    return;
                }
                var next = afterSpeechWatch;
                afterSpeechWatch = null;
                if (watchingSpeech) {
                    watchingSpeech = speechWatchReady = false;
                    interruptionStatus.Text = "";
                    if (CanInterrupt() && VisibleSession()) {
                        InterruptWorkflow();
                        status.Text = (failure ?? "Speech interruption ended.") +
                            " Workflow stopped. Check the app and type a correction or choose Talk.";
                    }
                }
                if (next != null && VisibleSession()) next();
            });
        }

        void StopSpeechWatch()
        {
            if (!watchingSpeech && !waitingForQuiet) return;
            if (waitingForQuiet)
                status.Text = "Listening paused. Type a correction or choose Talk.";
            waitingForQuiet = watchingSpeech = speechWatchReady = false;
            interruptionStatus.Text = "";
            if (speechWatch != null) speechWatch.Cancel();
        }

        void CompleteInterruption(bool quiet, bool visible, uint? lastInput)
        {
            if (!waitingForQuiet) return;
            waitingForQuiet = false;
            interruptionStatus.Text = "";
            if (quiet && visible && correctionInput.HasValue && correctionInput == lastInput && Apps && IsFloating &&
                stage == Stage.Idle && voiceConsent && handsFree.IsChecked == true &&
                input.Text.Length == 0 && recording == null && !speaking) {
                ListenAgain(false);
                return;
            }
            voiceConsent = false;
            handsFree.IsChecked = false;
            status.Text = "Interrupted. Listening paused. Check the app and choose Talk or type a correction.";
        }

        void InterruptWorkflow(bool spoken = false)
        {
            if (!CanInterrupt() || !VisibleSession()) return;
            ClearNotePointer();
            // RunSteps publishes navigation and read-only context only after
            // verification. A pending effect must not become a replay target.
            InvalidateDesktop();
            RetainCorrectionContext(spoken);
            // Leave the meter running only for a speech-triggered stop. It must
            // report a quiet boundary and release its capture before the next take.
            if (spoken) {
                watchingSpeech = speechWatchReady = false;
            } else {
                StopSpeechWatch();
                voiceConsent = false;
                handsFree.IsChecked = false;
            }
            if (helper != null) helper.Cancel();
            Reset(spoken ? "Interrupted. Pause, then wait for Listening before correcting." :
                "Interrupted. Check the app before continuing. Type a correction or choose Talk.");
            response.Clear();
            input.Clear();
            if (spoken) {
                waitingForQuiet = true;
                interruptionStatus.Text = "Microphone on · Waiting for a pause";
            } else input.Focus();
        }

        void DesktopClarify(string message)
        {
            DesktopEnd(message);
            // Only ordinary, recoverable clarifications can start another
            // turn. Never rearm for takeover, an uncertain effect or Stop.
            if (IsFloating && VisibleSession() && voiceConsent && handsFree.IsChecked == true)
                Reply(message);
        }

        void Cancel()
        {
            if (controlPicker != null) controlPicker.Close();
            draftControl = null;
            draftWindow = null;
            ClearDesktop();
            ClearRequest();
            Silence();
            voiceConsent = false;
            handsFree.IsChecked = false;
            if (helper != null) helper.Cancel();
            if (stage != Stage.Idle) response.Clear();
            Reset("Stopped");
        }

        void Reset(string message)
        {
            Silence();
            turn++;
            helper = null;
            target = null;
            token = goal = controller = null;
            Change(Stage.Idle, message);
        }

        void ListenAgain(bool afterPlayback)
        {
            if (voiceConsent && VisibleSession() && handsFree.IsChecked == true && !speaking && recording == null &&
                (stage == Stage.Question || stage == Stage.Idle) && input.Text.Length == 0) Talk(afterPlayback);
        }

        void Reply(string text)
        {
            response.Text = text;
            response.ScrollToHome();
            StopSpeechWatch();
            if (speechWatch != null) {
                afterSpeechWatch = () => Reply(text);
                return;
            }
            if (read.IsChecked != true || String.IsNullOrWhiteSpace(text)) { ListenAgain(false); return; }
            int current = ++audio;
            speaking = true;
            speak.Content = "Talk instead";
            if (voiceConsent && handsFree.IsChecked == true && VisibleSession()) {
                Action finish = delegate {
                    replyPlayback = null;
                    speaking = false;
                    speak.Content = "Talk";
                    interruptionStatus.Text = "";
                };
                replyPlayback = new InterruptibleSpeech(text,
                    () => audio == current && speaking && voiceConsent && handsFree.IsChecked == true &&
                        read.IsChecked == true && VisibleSession() && input.Text.Length == 0 && recording == null,
                    message => { if (current == audio) interruptionStatus.Text = message; },
                    interrupted => {
                        if (current != audio) return;
                        finish();
                        ListenAgain(!interrupted);
                    },
                    message => {
                        if (current != audio) return;
                        finish();
                        handsFree.IsChecked = false;
                        status.Text = message;
                    }, null);
                replyPlayback.Start();
                return;
            }
            Voice.Speak(text, delegate {
                if (audio != current) return;
                speaking = false;
                speak.Content = "Talk";
                ListenAgain(true);
            });
        }

        void RestoreInput()
        {
            recording = null;
            handsFree.IsEnabled = true;
            input.IsEnabled = submit.IsEnabled = true;
            mode.IsEnabled = stage == Stage.Idle;
            desktopBar.IsEnabled = mode.IsEnabled;
            speak.Content = "Talk";
            status.Text = stage == Stage.Idle ? "Ready" : "Enter new instructions";
            UpdatePresentation();
        }

        bool VoiceCommand(string text, bool automatic)
        {
            string command = text.Trim().TrimEnd('.', '!', '?').ToLowerInvariant();
            if (command == "stop" || command == "cancel") { Cancel(); return true; }
            if (automatic && (command == "pause listening" || command == "stop listening")) {
                voiceConsent = false;
                handsFree.IsChecked = false;
                status.Text = "Listening paused. Choose Hands-free to resume.";
                return true;
            }
            if (command != "finish") return false;
            if (stage == Stage.Question) Answer("Finish"); else Cancel();
            return true;
        }

        void Talk(bool afterPlayback)
        {
            if (!VisibleSession()) return;
            if (recording != null) { recording.Finish(); return; }
            if (replyPlayback != null) {
                EndPlayback(() => Talk(true));
                return;
            }
            afterPlayback |= speaking;
            Silence();
            if (speechWatch != null) {
                afterSpeechWatch = () => Talk(afterPlayback);
                return;
            }
            int current = audio;
            bool automatic = voiceConsent && handsFree.IsChecked == true;
            status.Text = automatic ? "Listening… Type to interrupt." : "Listening…";
            input.IsEnabled = automatic;
            submit.IsEnabled = mode.IsEnabled = false;
            desktopBar.IsEnabled = false;
            speak.Content = "Finish voice";
            handsFree.IsEnabled = automatic;
            recording = Voice.Record(automatic, text => {
                if (audio != current) return;
                RestoreInput();
                if (!VisibleSession() || (automatic && !voiceConsent)) return;
                if (VoiceCommand(text, automatic)) return;
                bool empty = input.Text.Length == 0;
                input.AppendText((empty ? "" : " ") + text);
                if (empty && automatic && voiceConsent && VisibleSession()) SendInput();
            }, message => {
                if (audio != current) return;
                RestoreInput();
                handsFree.IsChecked = false;
                status.Text = message;
            }, automatic && afterPlayback);
            UpdatePresentation();
        }

        void SendInput()
        {
            string text = input.Text.Trim();
            if (!submit.IsEnabled || text.Length == 0) return;
            if (replyPlayback != null) {
                EndPlayback(SendInput, input.Text);
                return;
            }
            var sendControl = TakeControlDraft(text);
            Silence();
            input.Clear();
            if (Apps && IsFloating && String.Equals(text.TrimEnd('.', '!', '?'), "finish", StringComparison.OrdinalIgnoreCase)) {
                Cancel();
                return;
            }
            ShowRequest(text);
            if (sendControl != null) { sendControl(); return; }
            if (Apps) { DesktopCommand(text); return; }
            if (stage == Stage.Question) { Answer(text); return; }
            if (stage == Stage.Paused) {
                if (Native) SwitchToTarget(delegate { Continue(new { op = "replan", token, text }); });
                else Continue(new { op = "resume", text });
                return;
            }
            goal = text;
            response.Text = goal;
            if (Native) {
                target = new ComputerTarget();
                try { controller = Bridge.Controller; }
                catch (System.IO.IOException) { Reset("Check the bundled Flow controller installation."); return; }
                catch (UnauthorizedAccessException) { Reset("Cannot access the bundled Flow controller."); return; }
                StartHelper(new { op = "controller", controller });
            } else if (mode.SelectedIndex == 0) Browser("offline");
            else StartHelper(new { op = "providers" });
        }

        void Browser(string provider)
        {
            StartHelper(new { op = "browser", text = goal, provider });
        }

        void StartHelper(object request)
        {
            int current = ++turn;
            Change(Stage.Working, "Preparing…");
            helper = Bridge.Run(request, item => {
                if (turn == current) Receive(item);
            }, error => {
                if (turn == current) {
                    handsFree.IsChecked = false;
                    Reset(error ?? "The helper closed before confirming the result.");
                }
            });
        }

        void Continue(object command)
        {
            Change(Stage.Working, "Working…");
            token = null;
            helper.Send(command);
        }

        void PrepareAnswer(string text)
        {
            // Match the browser's terminal answer before a result can trigger ListenAgain.
            if (String.Equals(text.Trim(), "finish", StringComparison.OrdinalIgnoreCase)) {
                voiceConsent = false;
                handsFree.IsChecked = false;
            }
            Silence();
        }

        void Answer(string text)
        {
            PrepareAnswer(text);
            Continue(new { op = "answer", token, text });
        }

        void SwitchToTarget(Action run)
        {
            Change(Stage.Working, "Switch to the target window now · 3");
            int current = turn, remaining = 30;
            bool selected = false;
            var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(100) };
            timer.Tick += delegate {
                if (turn != current) { timer.Stop(); return; }
                // Allow one transition from Flow. Once a target is observed,
                // don't accept a switch away and back during the countdown.
                if (selected || !target.IsWorkspace()) {
                    if (!target.Check()) {
                        timer.Stop();
                        Cancel();
                        status.Text = "Target changed. Start a new task.";
                        return;
                    }
                    selected = true;
                }
                if (--remaining > 0) {
                    if (remaining % 10 == 0)
                        status.Text = (selected ? "Keep the target in front · " : "Switch to the target window now · ") + remaining / 10;
                    return;
                }
                timer.Stop();
                if (target.Check()) run();
                else {
                    Cancel();
                    status.Text = "Target unavailable or changed. Start a new task.";
                }
            };
            timer.Start();
        }

        void Receive(Dictionary<string, object> item)
        {
            string kind = Bridge.Text(item, "event"), text = Bridge.Text(item, "text");
            token = Bridge.Text(item, "token");
            if (kind == "error" || kind == "cancelled") {
                handsFree.IsChecked = false;
                response.Text = text;
                Reset(kind == "error" ? "Task failed" : "Stopped");
            } else if (kind == "result") {
                Reset("Finished");
                Reply(text);
            } else if (kind == "providers") {
                turn++;
                helper = null;
                string provider = Bridge.Text(item, "selected");
                if (String.IsNullOrEmpty(provider)) { Reset("Choose a provider in settings."); return; }
                Change(Stage.Consent, "Share this task and browser observations with " + provider + "?");
                decisions.Children.Add(Kit.Btn("Share with " + provider, delegate { Browser(provider); }));
            } else if (kind == "ready") {
                turn++;
                helper = null;
                string identity = Bridge.Text(item, "identity");
                SwitchToTarget(delegate {
                    StartHelper(new { op = "computer", controller, identity, pid = target.Pid, text = goal });
                });
            } else if (kind == "paused" || (kind == "progress" && true.Equals(Bridge.Get(item, "paused")))) {
                Change(Stage.Paused, "Paused · Resume or enter new instructions");
                response.Text = text;
                decisions.Children.Add(Kit.Btn("Resume", delegate {
                    Silence();
                    if (Native) SwitchToTarget(delegate { Continue(new { op = "resume", token }); });
                    else Continue(new { op = "resume" });
                }));
            } else if (kind == "progress") {
                Change(Stage.Working, text);
                if (!Native) decisions.Children.Add(Kit.Btn("Pause", delegate { Continue(new { op = "pause" }); }));
            } else if (kind == "question") {
                Change(Stage.Question, "Ready for a follow-up");
                decisions.Children.Add(Kit.Btn("Finish", delegate { Answer("Finish"); }));
                decisions.Children.Add(Kit.Btn("Pause", delegate { Silence(); Continue(new { op = "pause" }); }));
                Reply(text);
            } else if (kind == "preview" || kind == "approval") {
                Review(item, text);
            } else {
                Cancel();
                status.Text = "Unexpected helper response. Task stopped.";
            }
        }

        void Review(Dictionary<string, object> item, string text)
        {
            if (String.IsNullOrEmpty(token) || String.IsNullOrWhiteSpace(text)) {
                Cancel();
                status.Text = "Missing review details. Task stopped.";
                return;
            }
            Change(Stage.Review, "Review the next action");
            if (Native) {
                object[] steps = Bridge.Get(item, "steps") as object[];
                if (steps != null) text += "\n\nPlan\n" + String.Join("\n", steps);
                text += "\n\nAfter approval, switch back to the same window.";
            } else {
                object[] actions = Bridge.Get(item, "actions") as object[];
                if (actions == null || actions.Length != 1 ||
                    String.IsNullOrEmpty(Bridge.Text(actions[0], "details"))) {
                    Cancel();
                    status.Text = "Missing browser action details. Task stopped.";
                    return;
                }
                text = Bridge.Text(actions[0], "details") + "\n\nPage\n" + text;
            }
            response.Text = text;
            response.ScrollToHome();
            string reviewToken = token;
            Button approve = Kit.Btn("Approve once", delegate {
                if (stage != Stage.Review || token != reviewToken) return;
                if (Native) SwitchToTarget(delegate { Continue(new { op = "approve", token = reviewToken }); });
                else Continue(new { op = "approve", token = reviewToken });
            }, true);
            decisions.Children.Add(approve);
            // A double-click on the previous decision must never confirm the next one.
            approve.IsEnabled = false;
            var delay = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(System.Windows.Forms.SystemInformation.DoubleClickTime) };
            delay.Tick += delegate {
                delay.Stop();
                approve.IsEnabled = stage == Stage.Review && reviewToken == token;
            };
            delay.Start();
            if (!Native) decisions.Children.Add(Kit.Btn("Skip", delegate { Continue(new { op = "deny", token }); }));
            decisions.Children.Add(Kit.Btn("Pause", delegate {
                if (Native) Continue(new { op = "pause", token });
                else Continue(new { op = "pause" });
            }));
        }
    }
}
