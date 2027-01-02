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
        DesktopWindow backWindow, navigationWindow;
        readonly List<DesktopWindow> provisionalWindows = new List<DesktopWindow>();

        void DiscardProvisionalWindows() {
            foreach (var window in provisionalWindows) window.Dispose();
            provisionalWindows.Clear();
        }

        void RememberNavigation(DesktopWindow window) {
            if (navigationWindow == window) return;
            backWindow = navigationWindow;
            navigationWindow = window;
        }
        const int MaxSteps = 32;
        const string WindowVerbs = @"focus|switch to|go back to|return to|maximize|maximise|restore|read|(?:inspect|list|show) (?:the )?controls in|do the same in|do the same with";
        const string ClauseStart = @"(?:now\b|please\b|focus\b|switch\b|go\b|return\b|maximi[sz]e\b|restore\b|read\b|inspect\b|list\b|show\b|do the same\b)";
        sealed class Step {
            internal string Verb, Label, Destination, NamedApp;
            internal DesktopWindow Window, To;
            public override string ToString() {
                return Verb + " " + Label + " · " + Window.Description +
                    (To == null ? "" : " → replace " + Destination + " · " + To.Description);
            }
        }
        static Step ParseStep(string line, DesktopWindow[] selected) {
            if (String.IsNullOrWhiteSpace(line) || line.Length > 512 || NativeControls.Sensitive(line)) return null;
            var match = Instruction(line.Trim(), @"\A(?:(focus|maximize|restore|read|list controls in|show controls in)(?: window)?|(?:find|where is) (.{1,150}?) in(?: window)?|copy (.{1,150}?) from(?: window)?) ([1-8])(?: to (.{1,150}?) in(?: window)? ([1-8]))?\z");
            if (!match.Success) return null;
            var g = match.Groups;
            int n = int.Parse(g[4].Value);
            if (n > selected.Length || g[3].Success != g[6].Success) return null;
            var step = new Step { Window = selected[n-1], Verb = g[1].Value.ToLowerInvariant() };
            if (g[2].Success) { step.Verb = "find"; step.Label = g[2].Value; }
            if (g[3].Success) {
                int dst = int.Parse(g[6].Value);
                if (n == dst || dst > selected.Length) return null;
                step.To = selected[dst-1];
                step.Verb = "copy";
                step.Label = g[3].Value;
                step.Destination = g[5].Value;
            }
            return step;
        }
        // Resolve references against the selected windows and earlier targets
        // in this plan. Titles and remembered operations stay local.
        DesktopWindow Referent(string name, DesktopWindow previous, DesktopWindow[] selected, DesktopWindow plannedCurrent) {
            name = name.Trim();
            string key = name.ToLowerInvariant();
            if (key == "it" || key == "that window" || key == "that app" || key == "there")
                return previous!=null && selected.Contains(previous) && previous.Valid() ? previous : null;
            if (key == "this window" || key == "this app") return plannedCurrent ?? windows.SelectedItem as DesktopWindow;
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
            if(key.StartsWith("app ",StringComparison.Ordinal)) name=key.Substring(4);
            var named = selected.Where(w => String.Equals(w.AppName, name, StringComparison.OrdinalIgnoreCase)).ToArray();
            return named.Length == 1 ? named[0] : null;
        }
        static string[] Clauses(string command) {
            return System.Text.RegularExpressions.Regex.Split(command.Trim().TrimEnd('.', '?', '!'),
                @",?\s+(?:and )?then\s+|(?<!\bnow),\s+(?=" + ClauseStart + @")|\s+and\s+(?=" + ClauseStart + @")|\r?\n",
                System.Text.RegularExpressions.RegexOptions.IgnoreCase |
                System.Text.RegularExpressions.RegexOptions.CultureInvariant,TimeSpan.FromMilliseconds(100));
        }
        static System.Text.RegularExpressions.Match WindowClause(string line) {
            return Instruction(line.Trim(), @"\A(?:now,? )?(?:please )?(?:(" + WindowVerbs +
                @") (.+)|((?:inspect|list|show)) its controls)\z");
        }
        static string NamedTarget(string line, out string verb) {
            verb = null;
            var match = WindowClause(line);
            if (!match.Success || !match.Groups[2].Success || NativeControls.Sensitive(line)) return null;
            if (Instruction(match.Groups[1].Value, @"\A(?:return to|go back to)\z").Success) return null;
            verb = WindowOperation(match.Groups[1].Value);
            if (verb != "focus" && verb != "list controls in" && verb != "maximize" && verb != "restore") return null;
            var name = Instruction(match.Groups[2].Value, @"\A(?:app )?([\p{L}_][\p{L}\p{N}_-]{0,79})\z");
            if (!name.Success || Instruction(name.Groups[1].Value,
                @"\A(?:it|there|back|one|two|three|four|five|six|seven|eight|not|never|no)\z").Success) return null;
            return name.Groups[1].Value;
        }
        static string WindowOperation(string text) {
            var verb = text.ToLowerInvariant();
            if (verb == "switch to" || verb == "go back to" || verb == "return to") return "focus";
            if (verb == "maximise") return "maximize";
            return verb.EndsWith("controls in", StringComparison.Ordinal) ? "list controls in" : verb;
        }
        bool CanRepeatForCorrection() {
            return lastVerified != null && lastVerified.To == null &&
                Instruction(lastVerified.Verb, @"\A(?:focus|read|find|(?:list|show) controls in)\z").Success;
        }
        void RetainCorrectionContext(bool spoken) {
            if (!spoken || !CanRepeatForCorrection()) lastVerified = null;
            if (!spoken) backWindow = null;
        }
        static string Correction(string command) {
            var match = Instruction(command, @"\A(?:(?:actually|no|wait),\s+|instead,?\s+)(.+)\z");
            return match.Success ? match.Groups[1].Value : null;
        }
        Step LocalStep(string line, Step previous,DesktopWindow back,DesktopWindow[] selected,
            DesktopWindow navigation = null, DesktopWindow plannedCurrent = null) {
            if (line.Length > 512 || NativeControls.Sensitive(line)) return null;
            var exact = ParseStep(line,selected);
            if (exact != null) return exact;
            if(Instruction(line.Trim(),@"\A(?:now,? )?(?:please )?(?:(?:go|switch) back|return to the previous (?:app|window))\z").Success) {
                if(back==null || !back.Valid() || !selected.Contains(back)) return null;
                return new Step {Window=back,Verb="focus"};
            }
            var match = WindowClause(line);
            if (!match.Success) return null;
            var target = Referent(match.Groups[3].Success ? "it" : match.Groups[2].Value,
                previous == null ? navigation : previous.Window,selected,plannedCurrent);
            if (target == null) return null;
            string verb = match.Groups[3].Success ? "list controls in" : WindowOperation(match.Groups[1].Value);
            if (verb.StartsWith("do the same",StringComparison.Ordinal)) {
                if (previous == null || !previous.Window.Valid() || previous.To != null) return null;
                return new Step { Window=target, Verb=previous.Verb, Label=previous.Label };
            }
            return new Step { Window=target, Verb=verb };
        }
        bool TryWorkflow(string command, bool correction) {
            if (Instruction(command, @"^(what did you do|show progress)\??$").Success) {
                Reply(lastWorkflow ?? "No completed steps in this session.");
                return true;
            }
            bool question = command.Contains("?");
            command = command.TrimEnd('.', '?', '!');
            if (command.StartsWith("set ",StringComparison.OrdinalIgnoreCase)) return false;
            if (correction && Instruction(command, @"\Athe other (?:one|app|window)\z").Success) {
                if (!CanRepeatForCorrection()) {
                    DesktopClarify("State the action and the window for this correction.");
                    return true;
                }
                command = "do the same in " + command;
            }
            if (IsFloating && Instruction(command,@"\A(?:read(?: window| screen)?|what do you see|(?:show|list) controls)\z").Success) {
                var activeWindow=windows.SelectedItem as DesktopWindow;
                StartWorkflow(new [] { new Step { Window=activeWindow,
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
            string[] lines = Clauses(command);
            if(lines.Length>MaxSteps) { DesktopClarify("Use up to 32 supported steps."); return true; }
            var steps = new List<Step>();
            var previous = lastVerified;
            var back=backWindow;
            var navigation=navigationWindow;
            var selected=windows.Items.Cast<DesktopWindow>().ToList();
            var pending=new List<DesktopWindow>();
            var stamp=DesktopWindow.LastInput();
            try {
                foreach (string line in lines) {
                    // Resolve every clause before changing focus. Ground new targets
                    // in a uniquely named, visible process window.
                    Step next = LocalStep(line,previous,back,selected.ToArray(),navigation,
                        steps.Count == 0 ? null : previous.Window);
                    string verb = null;
                    string app = IsFloating && !question ? NamedTarget(line, out verb) : null;
                    bool explicitDiscovery = Instruction(line.Trim(),
                        @"\A(?:now,? )?(?:please )?(?:switch to|focus) app ").Success;
                    if (app != null && (next == null || explicitDiscovery)) {
                        var matches = selected.Where(w => String.Equals(w.AppName, app, StringComparison.OrdinalIgnoreCase)).ToArray();
                        if (matches.Length > 1)
                            throw new InvalidOperationException();
                        if(!stamp.HasValue) throw new InvalidOperationException();
                        string identity;
                        var handle=DesktopWindow.ResolveNamed(app,stamp.Value,out identity);
                        var target=selected.FirstOrDefault(w=>w.Handle==handle);
                        if (matches.Length == 1 && matches[0] != target) throw new InvalidOperationException();
                        if(target==null) {
                            if(selected.Count>=8) throw new InvalidOperationException();
                            target=new DesktopWindow(handle,selected.Count+1,identity);
                            pending.Add(target);
                            selected.Add(target);
                        }
                        next=new Step {Verb=verb,Window=target,NamedApp=app};
                    }
                    if (next != null && next.NamedApp == null && pending.Contains(next.Window))
                        next.NamedApp = next.Window.AppName;
                    if (next != null && navigation != next.Window) {
                        back = navigation;
                        navigation = next.Window;
                    }
                    previous=next;
                    steps.Add(next);
                    if(next==null) break;
                }
                if (steps.All(s => s != null) && steps.Any(s => s.NamedApp != null &&
                    (!stamp.HasValue || !s.Window.StillNamed(s.NamedApp, stamp.Value))))
                    throw new InvalidOperationException();
            } catch(Exception) {
                foreach (var w in pending) w.Dispose();
                if(!stamp.HasValue || stamp!=DesktopWindow.LastInput() || !VisibleSession())
                    DesktopEnd("Input changed. Workflow stopped.");
                else DesktopClarify("Use Add window for an unavailable or ambiguous app, or check the full instruction.");
                return true;
            }
            try {
                if (lines.Length == 1) {
                    var one = steps[0];
                    if (one==null && (correction || Instruction(command,@"\A(?:now,? )?(?:please )?(?:do the same|focus|maximi[sz]e|restore|switch to|(?:go|switch) back|return to)\b").Success)) {
                        DesktopClarify("Use a window number or a unique selected app name. To repeat a task, complete a step first.");
                        return true;
                    }
                    if (one == null || (one.To != null && !IsFloating)) return false;
                }
                if (!stamp.HasValue || stamp != DesktopWindow.LastInput() || !VisibleSession()) {
                    DesktopEnd("Input changed. Workflow stopped."); return true;
                }
                if (pending.Count > 0 && steps.Any(s => s != null && s.To != null)) {
                    DesktopClarify("Add the windows before requesting a field transfer.");
                    return true;
                }
                provisionalWindows.AddRange(pending);
                pending.Clear();
                StartWorkflow(steps.ToArray(), question, workflowInput: stamp);
                return true;
            } catch {
                DesktopEnd(Lost);
                return true;
            } finally {
                foreach (var w in pending) w.Dispose();
            }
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
                    RememberNavigation(w);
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
                    var selected = windows.Items.Cast<DesktopWindow>().ToArray();
                    var steps = values.Select(value => ParseStep(value as string, selected)).ToArray();
                    // Never delegate a change of scope to a provider. Automatic
                    // floating proposals can only rearrange explicitly numbered
                    // windows. Image data and reads still require plan review.
                    bool routine = IsFloating && source == null && steps.All(s=>s!=null && s.To==null) &&
                        ExactRoutine(goalText, steps.Select(s=>s.Verb+" "+(windows.Items.IndexOf(s.Window)+1)).ToArray());
                    if (routine && (!sent.HasValue || sent!=DesktopWindow.LastInput())) {
                        DesktopEnd("Input changed. Workflow stopped."); return;
                    }
                    StartWorkflow(steps,!routine,source,sent);
                }
            }, error => { if (turn == stamp) Reset(error ?? "No plan returned."); });
        }
        void StartWorkflow(Step[] steps, bool review, DesktopWindow source = null, uint? workflowInput = null) {
            if (steps.Length == 0 || steps.Length > MaxSteps || steps.Any(s => s == null) || steps.Take(steps.Length-1).Any(s => s.To != null)) {
                response.Clear();
                const string unsupported = "Use up to 32 supported steps with selected windows. A transfer must come last.";
                if (IsFloating) DesktopClarify(unsupported);
                else DesktopEnd(unsupported);
                return;
            }
            // Refuse the whole proposal before any earlier step can change
            // focus or geometry if a later target disappeared during review.
            Func<bool> valid = () => (source == null || source.Valid()) &&
                steps.All(s => s.Window.Valid() && (s.To == null || s.To.Valid()));
            if (!valid()) { DesktopEnd(Lost); return; }
            bool direct = IsFloating && !review;
            uint? initialInput = direct ? workflowInput ?? DesktopWindow.LastInput() : null;
            Action run = delegate {
                if (!valid() || steps.Any(s => s.NamedApp != null &&
                    (!initialInput.HasValue || !s.Window.StillNamed(s.NamedApp, initialInput.Value)))) {
                    DesktopEnd(Lost); return;
                }
                response.Clear();
                input.Clear();
                lastWorkflow = null;
                lastVerified = null;
                RunSteps(steps, 0, direct ? initialInput : DesktopWindow.LastInput(), new List<string>());
            };
            if (direct) RunWithSpeechInterruption(run);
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
            if(step.NamedApp!=null && !w.StillNamed(step.NamedApp,stamp.Value)) { DesktopEnd(Lost); return; }
            if (!provisionalWindows.Contains(w)) windows.SelectedItem = w;
            response.Text = lastWorkflow ?? "";
            OnWindow(w, active => {
                Func<bool> live = () => active() && stamp == DesktopWindow.LastInput();
                if (!live() || (step.NamedApp!=null && !w.StillNamed(step.NamedApp,stamp.Value))) throw new InvalidOperationException();
                switch (step.Verb) {
                    case "focus": return "In front";
                    case "maximize": case "restore": return ResizeWindow(w.Handle, step.Verb == "maximize", live);
                    case "read": case "find": return WindowVision.Find(w.Handle, step.Label, live);
                    case "copy": return NativeControls.Read(w.Handle, MatchControl(w.Handle, step.Label, true, live), live);
                    default: return String.Join(", ", NativeControls.List(w.Handle, live).Select(c => c.Kind + " · " + c.Label).DefaultIfEmpty("No supported controls."));
                }
            }, result => {
                if (stamp != DesktopWindow.LastInput()) { DesktopEnd("Input changed. Workflow stopped."); return; }
                if (provisionalWindows.Contains(w)) {
                    if (!w.Current() || !w.StillNamed(step.NamedApp, stamp.Value)) {
                        DesktopEnd(Lost); return;
                    }
                    windows.Items.Add(w);
                    provisionalWindows.Remove(w);
                    windows.SelectedItem = w;
                }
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
                                            RememberNavigation(step.Window);
                                            RememberNavigation(step.To);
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
                RememberNavigation(w);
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
