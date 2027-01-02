using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Threading;

namespace Flow
{
    public sealed partial class ComputerPane
    {
        readonly WrapPanel desktopBar = new WrapPanel();
        readonly ComboBox windows = new ComboBox { MinWidth=130, MaxWidth=190, Margin=new Thickness(4) };
        readonly BlockingCollection<Action> desktopJobs = new BlockingCollection<Action>(1);
        bool Apps { get { return mode.SelectedIndex == 3; } }
        bool movingPanel;
        int desktopBusy;
        volatile int generation;
        DispatcherTimer desktopTimer;
        const string Lost = "Window changed or unavailable. Select the target again.";
        void BuildDesktopBar() {
            AutomationProperties.SetName(windows, "Selected Windows app");
            windows.SelectionChanged += delegate { response.Clear(); };
            desktopBar.Children.Add(windows);
            desktopBar.Children.Add(Kit.Btn("Add window", PickWindow));
            desktopBar.Children.Add(Kit.Btn("Read window", delegate { DesktopCommand("Read window"); }));
            desktopBar.Children.Add(Kit.Btn("Show controls", delegate { DesktopCommand("Show controls"); }));
            desktopBar.Children.Add(Kit.Btn("Ask about image", AskWindowImage));
            desktopBar.Children.Add(Kit.Btn("Plan with AI", PlanWorkflow));
            desktopBar.Children.Add(Kit.Btn("Plan from image", delegate { CaptureImage(true); }));
            desktopBar.Children.Add(Kit.Btn("Codex account", IsolatedAccount));
            desktopBar.Children.Add(Kit.Btn("Clear windows", Cancel));
            Add(desktopBar, Dock.Top);
            var worker = new Thread(delegate() {
                foreach (var action in desktopJobs.GetConsumingEnumerable()) action();
            }) { IsBackground=true, Name="Flow local window operations" };
            worker.SetApartmentState(ApartmentState.STA);
            worker.Start();
        }
        void InvalidateDesktop() {
            generation++;
            if (desktopTimer != null) { desktopTimer.Stop(); desktopTimer = null; }
        }
        void ClearDesktop() {
            InvalidateDesktop();
            lastWorkflow = null;
            lastVerified = null;
            foreach (DesktopWindow window in windows.Items) window.Dispose();
            windows.Items.Clear();
            if (Apps) {
                response.Clear();
                input.Clear();
            }
        }
        void DesktopEnd(string message) {
            InvalidateDesktop();
            Change(Stage.Idle, message);
        }
        void Tick(Action action) {
            int stamp = generation;
            desktopTimer = new DispatcherTimer { Interval=TimeSpan.FromMilliseconds(100) };
            desktopTimer.Tick += delegate { if (stamp == generation) action(); };
            desktopTimer.Start();
        }
        void PickWindow() {
            if (!VisibleSession() || stage != Stage.Idle || !Apps) return;
            if (windows.Items.Count >= 8) { status.Text="Clear windows before adding more."; return; }
            handsFree.IsChecked = false;
            Silence();
            InvalidateDesktop();
            Change(Stage.Working, "Switch to your window within 10 seconds to select it.");
            var watch = Stopwatch.StartNew();
            var owner = new WindowInteropHelper(Window.GetWindow(panel)).Handle;
            IntPtr candidate = IntPtr.Zero;
            var stable = Stopwatch.StartNew();
            Tick(delegate {
                if (!VisibleSession() || watch.ElapsedMilliseconds >= 10000) { DesktopEnd("Selection expired"); return; }
                IntPtr hwnd = DesktopWindow.GetForegroundWindow();
                if (hwnd != candidate || hwnd == owner || hwnd == IntPtr.Zero) {
                    candidate = hwnd; stable.Restart(); return;
                }
                if (stable.ElapsedMilliseconds < 650) return;
                try {
                    var selected = windows.Items.Cast<DesktopWindow>().FirstOrDefault(w => w.Handle == hwnd && w.Current());
                    if (selected == null) {
                        selected = new DesktopWindow(hwnd, windows.Items.Count + 1);
                        windows.Items.Add(selected);
                    }
                    windows.SelectedItem = selected;
                    lastVerified = null;
                    DesktopEnd("Added " + selected + ". Return to Flow to choose a task.");
                } catch (Exception) { DesktopEnd(Lost); }
            });
        }
        void ReviewDesktop(string message, string button, Action next) {
            InvalidateDesktop();
            int stamp = generation;
            Change(Stage.Review, "Review the target and next step");
            response.Text = message;
            response.ScrollToHome();
            var confirm = Kit.Btn(button, delegate {
                if (stamp != generation || !VisibleSession() || stage != Stage.Review) return;
                InvalidateDesktop();
                next();
            }, true);
            confirm.IsEnabled = false;
            decisions.Children.Add(confirm);
            decisions.Children.Add(Kit.Btn("Discard", delegate { response.Clear(); DesktopEnd("Discarded"); }));
            var elapsed = Stopwatch.StartNew();
            Tick(delegate {
                if (elapsed.ElapsedMilliseconds >= 30000) { response.Clear(); DesktopEnd("Review expired"); }
                else if (elapsed.ElapsedMilliseconds >= System.Windows.Forms.SystemInformation.DoubleClickTime)
                    confirm.IsEnabled = true;
            });
        }

        // Do not block the dispatcher or queue work behind a stalled provider.
        void OnWindow<T>(DesktopWindow window, Func<Func<bool>, T> work, Action<T> done, bool writing=false, uint? workflowInput=null) {
            InvalidateDesktop();
            if (!VisibleSession() || !window.Valid()) { DesktopEnd(Lost); return; }
            if (Volatile.Read(ref desktopBusy) != 0) { DesktopEnd("Waiting for the previous app to respond."); return; }
            if (writing && !workflowInput.HasValue) {
                workflowInput = DesktopWindow.LastInput();
                if (!workflowInput.HasValue) { DesktopEnd("Cannot verify input."); return; }
            }
            if (workflowInput.HasValue && workflowInput != DesktopWindow.LastInput()) {
                DesktopEnd("Input changed. Workflow stopped."); return;
            }
            Change(Stage.Working, "Switch to " + window + " if it is not in front.");
            window.Activate();
            var watch = Stopwatch.StartNew();
            Tick(delegate {
                if (watch.ElapsedMilliseconds >= 5000 || !window.Valid()) { DesktopEnd(Lost); return; }
                if (workflowInput.HasValue && workflowInput != DesktopWindow.LastInput()) {
                    DesktopEnd("Input changed. Workflow stopped."); return;
                }
                if (!window.Current()) return;
                InvalidateDesktop();
                if (Interlocked.CompareExchange(ref desktopBusy, 1, 0) != 0) {
                    DesktopEnd("Waiting for the previous app to respond."); return;
                }
                int stamp = generation;
                watch.Restart();
                uint? inputStamp = DesktopWindow.LastInput();
                status.Text = "Working in " + window;
                string failed = writing ? "Effect unconfirmed. Check the app before continuing."
                    : "Unavailable, protected or changed target. Review the window again.";
                Tick(delegate {
                    if (!window.Current() || watch.ElapsedMilliseconds >= 10000) DesktopEnd(failed);
                });
                desktopJobs.Add(delegate {
                    Func<bool> active = () => stamp == generation && !locked && watch.ElapsedMilliseconds < 10000 && window.Current()
                        && inputStamp.HasValue && (!workflowInput.HasValue || workflowInput == inputStamp) && inputStamp == DesktopWindow.LastInput();
                    string error = null;
                    T result = default(T);
                    try {
                        if (!active()) throw new InvalidOperationException();
                        result = work(active);
                        if (!active()) error = failed;
                    } catch (WindowVision.Refused ex) { error = ex.Message; }
                    catch (Exception) { error = failed; }
                    finally { Interlocked.Exchange(ref desktopBusy, 0); }
                    Dispatcher.BeginInvoke(new Action(delegate {
                        if (generation != stamp || !VisibleSession()) return;
                        InvalidateDesktop();
                        if (error != null || !window.Current()) { DesktopEnd(error ?? failed); return; }
                        done(result);
                    }));
                });
            });
        }

        static NativeControl MatchControl(IntPtr hwnd, string name, bool edit, Func<bool> active) {
            return NativeControls.List(hwnd, active).Single(c => c.Editable == edit &&
                String.Equals(c.Label, name, StringComparison.OrdinalIgnoreCase));
        }

        void ReviewWrite(DesktopWindow window, string name, string value, string source, string verb = null) {
            bool edit = value != null;
            OnWindow(window, active => MatchControl(window.Handle, name, edit, active), control => {
                if (verb != null && !String.Equals(verb, control.Kind, StringComparison.OrdinalIgnoreCase)) {
                    DesktopEnd("Control type changed or unsupported. Use Show controls.");
                    return;
                }
                string effect = edit ? "Replace the entire field with\n\n" + value : "Activate this control once.";
                ReviewDesktop(source + window.Description + "\n" + control.Kind + " · " + control.Label + "\n\n" + effect,
                    "Approve once", delegate {
                        response.Clear();
                        OnWindow(window, active => NativeControls.Apply(window.Handle, control, value ?? "", active),
                            result => {
                                DesktopEnd("Action result");
                                Reply(result);
                            }, true);
                    });
            });
        }

        void CopyField(Match request) {
            var part = request.Groups;
            int from = int.Parse(part[2].Value), to = int.Parse(part[4].Value);
            if (from > windows.Items.Count || to > windows.Items.Count || from == to) {
                DesktopEnd("Choose two different windows from the list."); return;
            }
            var src = (DesktopWindow)windows.Items[from-1];
            var dst = (DesktopWindow)windows.Items[to-1];
            string field = part[1].Value, name = part[3].Value;
            string route = src.Description + " · " + field + "\n→ " + dst.Description + " · " + name;
            ReviewDesktop("Read this field locally for a transfer?\n\n" + route, "Read source", delegate {
                OnWindow(src, active => NativeControls.Read(src.Handle, MatchControl(src.Handle, field, true, active), active), value => {
                    if (String.IsNullOrWhiteSpace(value) || value.Length > 4096) {
                        DesktopEnd("Choose a nonempty field of at most 4,096 characters."); return;
                    }
                    ReviewDesktop("Switch and inspect the destination?\n\n" + route + "\n\n" + value, "Inspect destination",
                        delegate {
                            windows.SelectedItem = dst;
                            ReviewWrite(dst, name, value, "From " + src.Description + " · " + field + "\nTo ");
                        });
                });
            });
        }

        static Match Instruction(string input, string pattern) {
            return Regex.Match(input, pattern, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));
        }
        void FocusNamedApp(string app) {
            Silence();
            InvalidateDesktop();
            response.Clear();
            lastWorkflow=null;
            lastVerified=null;
            var stamp=DesktopWindow.LastInput();
            if(!stamp.HasValue || windows.Items.Count>=8 || NativeControls.Sensitive(app)) {
                DesktopEnd("Choose one eligible window or clear the current selection."); return;
            }
            try {
                string identity;
                int pid;
                var hwnd=DesktopWindow.FocusNamed(app,stamp.Value,out identity,out pid);
                Change(Stage.Working,"Checking the foreground window…");
                var watch=Stopwatch.StartNew();
                Tick(delegate {
                    if (!VisibleSession() || stamp!=DesktopWindow.LastInput() || watch.ElapsedMilliseconds>3000) {
                        DesktopEnd(Lost); return;
                    }
                    if(DesktopWindow.GetForegroundWindow()!=hwnd) return;
                    try {
                        if(NativeControls.Identify(hwnd,pid)!=identity) throw new InvalidOperationException();
                        var target=windows.Items.Cast<DesktopWindow>().FirstOrDefault(w=>w.Handle==hwnd);
                        if(target==null) {
                            target=new DesktopWindow(hwnd,windows.Items.Count+1);
                            windows.Items.Add(target);
                        }
                        if(!target.Current()) throw new InvalidOperationException();
                        windows.SelectedItem=target;
                        input.Clear();
                        lastVerified=new Step {Window=target,Verb="focus"};
                        lastWorkflow=target+" · In front";
                        DesktopEnd("Workflow complete");
                        Reply(lastWorkflow);
                    } catch(Exception) { DesktopEnd(Lost); }
                });
            } catch(Exception) { DesktopEnd("Use Add window for an unavailable or ambiguous app."); }
        }
        void DesktopCommand(string command) {
            if (!Apps || !VisibleSession() || stage != Stage.Idle) return;
            if(IsFloating) {
                var named=Instruction(command.Trim(),@"\A(?:switch to|focus) app ([\p{L}\p{N}_-]{1,80})\z");
                if(named.Success) { FocusNamedApp(named.Groups[1].Value); return; }
            }
            var window = windows.SelectedItem as DesktopWindow;
            if (window == null) { status.Text = "Add a window first."; return; }
            if (command.Length > 4096) { status.Text = "Use at most 4,096 characters."; return; }
            Silence();
            response.Clear();
            if (TryWorkflow(command)) return;
            lastVerified = null;
            var copy = Instruction(command, @"^copy (.{1,150}?) from ([1-8]) to (.{1,150}?) in ([1-8])$");
            var edit = Instruction(command, @"^set (.{1,150}?) to ([\s\S]+)$");
            var click = Instruction(command, @"^(click|press|select|toggle|expand|collapse) (.{1,150})$");
            var find = Instruction(command, @"^(?:find|where is) (.{1,150}?)\??$");
            if (copy.Success) { CopyField(copy); return; }
            bool vision = find.Success || Instruction(command, @"^(?:read(?: window| screen)?|what do you see\??)$").Success;
            bool list = Instruction(command, @"^(?:show|list) controls$").Success;
            if (!vision && !list && !edit.Success && !click.Success) {
                status.Text = "Try Read window, Show controls, Click, Set or Copy."; return;
            }
            ReviewDesktop("Switch to " + window.Description + " and " + (vision ? "read visible text locally?" : "inspect its controls?") +
                "\n\n" + command, "Switch and inspect", delegate {
                    if (vision || list) {
                        OnWindow(window, active => {
                            if (vision) return WindowVision.Find(window.Handle, find.Success ? find.Groups[1].Value : null, active);
                            var items = NativeControls.List(window.Handle, active);
                            return items.Count == 0 ? "No supported controls." :
                                String.Join("\n", items.Select(c => c.Kind + " · " + c.Label));
                        }, text => {
                            DesktopEnd("Local inspection");
                            response.Text = text;
                            response.ScrollToHome();
                        });
                    } else if (edit.Success) ReviewWrite(window, edit.Groups[1].Value, edit.Groups[2].Value, "");
                    else {
                        string verb = click.Groups[1].Value.ToLowerInvariant();
                        ReviewWrite(window, click.Groups[2].Value, null, "", verb == "click" || verb == "press" ? "Button" : verb);
                    }
                });
        }
    }
}
