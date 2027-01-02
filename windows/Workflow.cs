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
        Step lastVerified;
        const int MaxSteps = 32;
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
        // Resolve names only against the user's selected windows. Neither
        // titles nor the remembered operation are sent to a provider.
        DesktopWindow Referent(string name, DesktopWindow previous) {
            string key = name.Trim().ToLowerInvariant();
            var selected = windows.Items.Cast<DesktopWindow>().ToArray();
            if (key == "it" || key == "that window" || key == "that app")
                return previous;
            if (key == "this window" || key == "this app") return windows.SelectedItem as DesktopWindow;
            if (key == "the other window" || key == "the other app" || key == "the other one")
                return selected.Length == 2 && previous != null && selected.Contains(previous) && previous.Valid() ?
                    selected.Single(w => w != previous) : null;
            var n = Instruction(key, @"\A(?:window )?([1-8]|one|two|three|four|five|six|seven|eight)\z");
            if (n.Success) {
                string number = n.Groups[1].Value;
                int index;
                if (!int.TryParse(number, out index))
                    index = Array.IndexOf("zero one two three four five six seven eight".Split(' '),number);
                return index > 0 && index <= selected.Length ? selected[index-1] : null;
            }
            var named = selected.Where(w => String.Equals(w.AppName, name, StringComparison.OrdinalIgnoreCase)).ToArray();
            return named.Length == 1 ? named[0] : null;
        }
        Step LocalStep(string line, Step previous) {
            if (line.Length > 512 || NativeControls.Sensitive(line)) return null;
            var exact = ParseStep(line);
            if (exact != null) return exact;
            var match = Instruction(line.Trim(), @"\A(?:please )?(focus|switch to|maximize|maximise|restore|read|list controls in|show controls in|do the same in|do the same with) (.+)\z");
            if (!match.Success) return null;
            var target = Referent(match.Groups[2].Value, previous == null ? null : previous.Window);
            if (target == null) return null;
            string verb = match.Groups[1].Value.ToLowerInvariant();
            if (verb.StartsWith("do the same",StringComparison.Ordinal)) {
                if (previous == null || !previous.Window.Valid() || previous.To != null) return null;
                return new Step { Window=target, Verb=previous.Verb, Label=previous.Label };
            }
            return new Step { Window=target, Verb=verb=="switch to" ? "focus" : verb=="maximise" ? "maximize" : verb };
        }
        bool TryWorkflow(string command) {
            if (Instruction(command, @"^(what did you do|show progress)\??$").Success) {
                Reply(lastWorkflow ?? "No completed steps in this session.");
                return true;
            }
            bool question = command.Contains("?");
            command = command.TrimEnd('.', '?', '!');
            if (command.StartsWith("set ",StringComparison.OrdinalIgnoreCase)) return false;
            if (IsFloating && Instruction(command,@"\A(?:read(?: window| screen)?|what do you see|(?:show|list) controls)\z").Success) {
                var selected=windows.SelectedItem as DesktopWindow;
                StartWorkflow(new [] { new Step { Window=selected,
                    Verb=command.EndsWith("controls",StringComparison.OrdinalIgnoreCase)?"list controls in":"read" } }, question);
                return true;
            }
            var seek = Instruction(command, @"\Afind control (.{1,128}?) across (?:selected )?windows\z");
            if (seek.Success) {
                string label=seek.Groups[1].Value;
                if (NativeControls.Sensitive(label)) { DesktopEnd("Choose a non-sensitive control."); return true; }
                var targets=windows.Items.Cast<DesktopWindow>().ToArray();
                Action run=()=>SearchWindows(targets,label,0,DesktopWindow.LastInput(),null,null);
                if (IsFloating && !question) run();
                else ReviewDesktop("Inspect local controls and focus the unique match for “"+label+"”?\n\n"+
                    String.Join("\n",targets.Select(t=>t.Description)), "Run workflow", run);
                return true;
            }
            string[] lines = System.Text.RegularExpressions.Regex.Split(command, @"(?i),?\s+(?:and )?then\s+|\r?\n");
            var steps = new List<Step>();
            var previous = lastVerified;
            if (lines.Length <= MaxSteps) foreach (string line in lines) {
                previous = LocalStep(line, previous);
                steps.Add(previous);
            }
            if (lines.Length == 1) {
                var one = steps[0];
                if (one==null && Instruction(command,@"\A(?:do the same|focus|maximize|restore|switch to)\b").Success) {
                    DesktopEnd("Target unclear");
                    Reply("Use a window number or a unique selected app name. To repeat a task, complete a step first.");
                    return true;
                }
                if (one == null || (one.To != null && !IsFloating)) return false;
            }
            StartWorkflow(steps.ToArray(), question);
            return true;
        }
        // Search only the selected windows, then revisit the sole match.
        // No value is read back or button invoked to resolve a reference.
        void SearchWindows(DesktopWindow[] targets,string label,int index,uint? stamp,DesktopWindow found,NativeControl evidence) {
            if (!stamp.HasValue || stamp!=DesktopWindow.LastInput() || !VisibleSession() || targets.Any(t=>!t.Valid())) {
                DesktopEnd("Input or window changed. Search stopped."); return;
            }
            if (index==0) { lastVerified=null; lastWorkflow=null; response.Clear(); }
            bool confirming=index==targets.Length;
            var w=confirming ? found : targets[index];
            if (w==null) { DesktopEnd("No matching control"); Reply("No matching control found in the selected windows."); return; }
            windows.SelectedItem=w;
            OnWindow(w,active=>NativeControls.Matches(w.Handle,label,active), matches=>{
                if (stamp!=DesktopWindow.LastInput() || targets.Any(t=>!t.Valid())) { DesktopEnd(Lost); return; }
                if (confirming) {
                    if (matches.Length!=1 || matches[0].Key!=evidence.Key || matches[0].Context!=evidence.Context ||
                        matches[0].State!=evidence.State) { DesktopEnd(Lost); return; }
                    lastWorkflow=w+" · "+matches[0]+" · In front";
                    lastVerified=new Step { Window=w, Verb="focus" };
                    DesktopEnd("Workflow complete");
                    Reply(lastWorkflow);
                } else if (matches.Length>1 || (matches.Length>0 && found!=null)) {
                    DesktopEnd("Multiple matches"); Reply("Which window do you mean? Use its number.");
                } else SearchWindows(targets,label,index+1,stamp,matches.Length==1?w:found,matches.FirstOrDefault()??evidence);
            }, false, stamp);
        }
        void PlanWorkflow() {
            string goalText = input.Text.Trim();
            if (!Apps || !VisibleSession() || stage != Stage.Idle || recording != null) return;
            if (windows.Items.Count == 0 || goalText.Length == 0 || NativeControls.Sensitive(goalText)) {
                status.Text = "Select windows and enter a non-sensitive task with window numbers."; return;
            }
            handsFree.IsChecked = false;
            Silence();
            ReviewDesktop("Send only this instruction to Codex for planning? Provider quota may apply. No screenshots or control values are included." +
                (IsFloating ? " Window switching and resizing may run automatically." : "") + "\n\n" + goalText,
                "Share instruction", delegate { RequestWorkflow(goalText, null, null); });
        }
        // A provider can propose an action but cannot authorize one. Match
        // every clause in order against the exact operations to be dispatched.
        static bool ExactRoutine(string goal, string[] operations) {
            if (String.IsNullOrWhiteSpace(goal) || goal.Length > 4096 || operations == null ||
                operations.Length == 0 || operations.Length > MaxSteps) return false;
            var clauses = System.Text.RegularExpressions.Regex.Split(goal.Trim(), @",? (?:and )?then ",
                System.Text.RegularExpressions.RegexOptions.IgnoreCase | System.Text.RegularExpressions.RegexOptions.CultureInvariant,
                TimeSpan.FromMilliseconds(100));
            if (clauses.Length != operations.Length) return false;
            for (int i=0; i<clauses.Length; i++) {
                var match=Instruction(clauses[i],@"\A(focus|maximize|restore) +(?:window +)?([1-8])\z");
                if (!match.Success || !String.Equals(operations[i],match.Groups[1].Value.ToLowerInvariant()+" "+match.Groups[2].Value,
                    StringComparison.Ordinal)) return false;
            }
            return true;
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
            uint? sent = DesktopWindow.LastInput();
            helper = Bridge.Run(new { op="workflow", goal=goalText, share=true, image }, item => {
                if (stamp != turn || !VisibleSession()) return;
                var values = Bridge.Get(item,"steps") as object[];
                Reset("Cannot plan this task. Check the Codex selection and sign-in.");
                if (Bridge.Text(item,"event") == "workflow" && values != null) {
                    var steps = values.Select(value => ParseStep(value as string)).ToArray();
                    // Never delegate a change of scope to a provider. Automatic
                    // floating proposals can only rearrange explicitly numbered
                    // windows. Image data and reads still require plan review.
                    bool routine = IsFloating && source == null && steps.All(s=>s!=null && s.To==null) &&
                        ExactRoutine(goalText, steps.Select(s=>s.Verb+" "+(windows.Items.IndexOf(s.Window)+1)).ToArray());
                    if (routine && (!sent.HasValue || sent!=DesktopWindow.LastInput())) {
                        DesktopEnd("Input changed. Workflow stopped."); return;
                    }
                    StartWorkflow(steps,!routine,source);
                }
            }, error => { if (turn == stamp) Reset(error ?? "No plan returned."); });
        }
        void StartWorkflow(Step[] steps, bool review, DesktopWindow source = null) {
            if (steps.Length == 0 || steps.Length > MaxSteps || steps.Any(s => s == null) || steps.Take(steps.Length-1).Any(s => s.To != null)) {
                response.Clear();
                DesktopEnd("Use up to 32 supported steps with selected windows. A transfer must come last.");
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
                lastVerified = null;
                RunSteps(steps, 0, DesktopWindow.LastInput(), new List<string>());
            };
            if (IsFloating && !review) run();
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
                                            lastVerified = new Step { Verb="focus",Window=step.To };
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
                lastVerified = step;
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
