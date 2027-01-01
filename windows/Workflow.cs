using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Automation;

namespace Flow {
    public sealed partial class ComputerPane {
        string lastWorkflow;
        sealed class Step {
            internal string Verb, Label, Destination;
            internal DesktopWindow Window, To;
            public override string ToString() {
                return Verb + " " + Label + " · " + Window.Description +
                    (To == null ? "" : " → replace " + Destination + " · " + To.Description);
            }
        }
        Step ParseStep(string line) {
            if (String.IsNullOrWhiteSpace(line) || line.Length > 512 || NativeControls.Sensitive(line)) return null;
            var match = Instruction(line.Trim(), @"\A(?:(focus|maximize|restore|read|list controls in|show controls in)(?: window)?|(?:find|where is) (.{1,150}?) in(?: window)?|copy (.{1,150}?) from(?: window)?) ([1-8])(?: to (.{1,150}?) in(?: window)? ([1-8]))?\z");
            if (!match.Success) return null;
            var g = match.Groups;
            int n = int.Parse(g[4].Value);
            if (n > windows.Items.Count || g[3].Success != g[6].Success) return null;
            var step = new Step { Window = (DesktopWindow)windows.Items[n-1], Verb = g[1].Value.ToLowerInvariant() };
            if (g[2].Success) { step.Verb = "find"; step.Label = g[2].Value; }
            if (g[3].Success) {
                int dst = int.Parse(g[6].Value);
                if (n == dst || dst > windows.Items.Count) return null;
                step.To = (DesktopWindow)windows.Items[dst-1];
                step.Verb = "copy";
                step.Label = g[3].Value;
                step.Destination = g[5].Value;
            }
            return step;
        }
        bool TryWorkflow(string command) {
            if (Instruction(command, @"^(what did you do|show progress)\??$").Success) {
                Reply(lastWorkflow ?? "No completed steps in this session.");
                return true;
            }
            command = command.TrimEnd('.', '?', '!');
            string[] lines = System.Text.RegularExpressions.Regex.Split(command, @"(?i)\s+then\s+|\r?\n");
            if (lines.Length == 1) {
                var one = ParseStep(command);
                if (one == null || (one.To != null && !IsFloating)) return false;
            } else if (Instruction(command, @"^set ").Success) return false;
            StartWorkflow(lines, false);
            return true;
        }
        void PlanWorkflow() {
            string goalText = input.Text.Trim();
            if (!Apps || !VisibleSession() || stage != Stage.Idle || recording != null) return;
            if (windows.Items.Count == 0 || goalText.Length == 0 || NativeControls.Sensitive(goalText)) {
                status.Text = "Select windows and enter a non-sensitive task with window numbers."; return;
            }
            handsFree.IsChecked = false;
            Silence();
            ReviewDesktop("Send only this instruction to Codex for planning? Provider quota may apply. No screenshots or control values are included.\n\n" + goalText,
                "Share instruction", delegate { RequestWorkflow(goalText, null, null); });
        }
        void RequestWorkflow(string goalText, DesktopWindow source, byte[] png) {
            object image = null;
            if (source != null) {
                int number = windows.Items.IndexOf(source) + 1;
                if (number < 1 || !source.Valid()) { DesktopEnd(Lost); return; }
                image = new { window=number, share=true, png=Convert.ToBase64String(png) };
            }
            response.Clear();
            Change(Stage.Working, "Planning with Codex…");
            int stamp = ++turn;
            helper = Bridge.Run(new { op="workflow", goal=goalText, share=true, image }, item => {
                if (stamp != turn || !VisibleSession()) return;
                var values = Bridge.Get(item,"steps") as object[];
                Reset("Cannot plan this task. Check the Codex selection and sign-in.");
                if (Bridge.Text(item,"event") == "workflow" && values != null)
                    StartWorkflow(values.Select(value => value as string).ToArray(), true, source);
            }, error => { if (turn == stamp) Reset(error ?? "No plan returned."); });
        }
        void StartWorkflow(string[] lines, bool proposed, DesktopWindow source = null) {
            var steps = lines.Length <= 8 ? lines.Select(ParseStep).ToArray() : new Step[0];
            if (steps.Length == 0 || steps.Any(s => s == null) || steps.Take(steps.Length-1).Any(s => s.To != null)) {
                response.Clear();
                DesktopEnd("Use up to eight supported steps with window numbers. A transfer must come last.");
                return;
            }
            // Refuse the whole proposal before any earlier step can change
            // focus or geometry if a later target disappeared during review.
            Func<bool> valid = () => (source == null || source.Valid()) &&
                steps.All(s => s.Window.Valid() && (s.To == null || s.To.Valid()));
            if (!valid()) { DesktopEnd(Lost); return; }
            Action run = delegate {
                if (!valid()) { DesktopEnd(Lost); return; }
                response.Clear();
                input.Clear();
                lastWorkflow = null;
                RunSteps(steps, 0, DesktopWindow.LastInput(), new List<string>());
            };
            if (IsFloating && !proposed) run();
            else ReviewDesktop("Run these steps in order? A field replacement needs separate confirmation.\n\n" +
                String.Join("\n", steps.Select((s,i) => (i+1) + ". " + s)), "Run workflow", run);
        }

        void RunSteps(Step[] steps, int index, uint? stamp, List<string> completed) {
            if (!stamp.HasValue || stamp != DesktopWindow.LastInput() || !VisibleSession()) {
                DesktopEnd("Input changed. Workflow stopped."); return;
            }
            if (index == steps.Length) {
                DesktopEnd("Workflow complete");
                Reply(lastWorkflow);
                return;
            }
            var step = steps[index];
            var w = step.Window;
            windows.SelectedItem = w;
            response.Text = lastWorkflow ?? "";
            OnWindow(w, active => {
                Func<bool> live = () => active() && stamp == DesktopWindow.LastInput();
                if (!live()) throw new InvalidOperationException();
                switch (step.Verb) {
                    case "focus": return "In front";
                    case "maximize": case "restore": return ResizeWindow(w.Handle, step.Verb == "maximize", live);
                    case "read": case "find": return WindowVision.Find(w.Handle, step.Label, live);
                    case "copy": return NativeControls.Read(w.Handle, MatchControl(w.Handle, step.Label, true, live), live);
                    default: return String.Join(", ", NativeControls.List(w.Handle, live).Select(c => c.Kind + " · " + c.Label).DefaultIfEmpty("No supported controls."));
                }
            }, result => {
                if (stamp != DesktopWindow.LastInput()) { DesktopEnd("Input changed. Workflow stopped."); return; }
                if (step.To != null) {
                    if (String.IsNullOrWhiteSpace(result) || result.Length > 4096) { DesktopEnd("Source unavailable."); return; }
                    windows.SelectedItem = step.To;
                    OnWindow(step.To, active => MatchControl(step.To.Handle, step.Destination, true, active), target => {
                        if (stamp != DesktopWindow.LastInput()) { DesktopEnd("Input changed. Workflow stopped."); return; }
                        ReviewDesktop("Replace this entire field with the captured snapshot?\n\n" + step + "\n\n" + result,
                            "Replace once", delegate {
                                response.Clear();
                                OnWindow(step.To, active => NativeControls.Apply(step.To.Handle, target, result, active),
                                    outcome => {
                                        if (outcome.StartsWith("Verified Edit",StringComparison.Ordinal)) {
                                            completed.Add(step.To + " · " + outcome);
                                            lastWorkflow = String.Join("\n",completed);
                                            DesktopEnd("Workflow complete");
                                            Reply(lastWorkflow);
                                        } else { DesktopEnd("Workflow stopped"); Reply(outcome); }
                                    }, true);
                            });
                    }, false, stamp);
                    return;
                }
                completed.Add(w + " · " + result);
                lastWorkflow = String.Join("\n",completed);
                RunSteps(steps, index+1, stamp, completed);
            }, step.Verb == "maximize" || step.Verb == "restore", stamp);
        }

        [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr hwnd);
        static string ResizeWindow(IntPtr hwnd, bool maximize, Func<bool> live) {
            var element = AutomationElement.FromHandle(hwnd);
            var pattern = (WindowPattern)element.GetCurrentPattern(WindowPattern.Pattern);
            var desired = maximize ? WindowVisualState.Maximized : WindowVisualState.Normal;
            var initial = element.Current.BoundingRectangle;
            if (!live() || pattern.Current.IsModal || (maximize && !pattern.Current.CanMaximize))
                throw new InvalidOperationException();
            bool changed = pattern.Current.WindowVisualState != desired;
            if (changed) {
                if (!live()) throw new InvalidOperationException();
                pattern.SetWindowVisualState(desired);
            }
            for (int i=0; i<12 && live(); ++i) {
                var bounds = element.Current.BoundingRectangle;
                var area = System.Windows.Forms.Screen.FromHandle(hwnd).WorkingArea;
                bool fills = bounds.Left <= area.Left+1 && bounds.Top <= area.Top+1 &&
                    bounds.Right >= area.Right-1 && bounds.Bottom >= area.Bottom-1;
                if (pattern.Current.WindowVisualState == desired && IsZoomed(hwnd) == maximize &&
                    (!changed || initial != bounds) && (!maximize || fills) && !bounds.IsEmpty && live())
                    return (changed ? "Verified " : "Already ") + (maximize ? "maximized" : "restored");
                Thread.Sleep(50);
            }
            throw new InvalidOperationException();
        }
    }
}
