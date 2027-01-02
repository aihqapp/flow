using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace Flow {
    public sealed partial class ComputerPane {
        enum InboxOp { Open, Compute, Clear, Maximize, Restore, Point, Click }
        sealed class InboxStep {
            internal InboxOp Op;
            internal string Expression;
            internal bool Notes;
        }
        readonly Queue<string> appEffects=new Queue<string>();
        DesktopWindow noteTarget, calculationTarget;
        NoteActions notePointer;
        void ClearNotePointer() {
            if(notePointer!=null) notePointer.Dispose();
            notePointer=null;
        }
        void ClearAppConversation() {
            ClearNotePointer();
            noteTarget=calculationTarget=null;
            appEffects.Clear();
        }
        static InboxStep ParseInbox(string line) {
            if(line.Contains("?") && !Instruction(line.Trim(),@"\Awhere [^?]+\?\z").Success) return null;
            string text=Regex.Replace(line.Trim(),@"^(?:please\s+)?","",RegexOptions.IgnoreCase).TrimEnd('.','?','!');
            var window=Instruction(text,@"\A(open|launch|maximi[sz]e|restore) (?:the )?(calc(?:ulator)?|notes|notepad)(?: app| window)?\z");
            if(window.Success) {
                string verb=window.Groups[1].Value.ToLowerInvariant();
                return new InboxStep {
                    Op=verb.StartsWith("max",StringComparison.Ordinal)?InboxOp.Maximize:verb=="restore"?InboxOp.Restore:InboxOp.Open,
                    Notes=!window.Groups[2].Value.StartsWith("calc",StringComparison.OrdinalIgnoreCase)
                };
            }
            if(Instruction(text,@"\Aclear (?:the )?calc(?:ulator)?(?: values?| display)?\z").Success) return new InboxStep {Op=InboxOp.Clear};
            if(Instruction(text,@"\A(?:where (?:can I |do I |should I |to |is (?:the )?)|(?:show me |point to )(?:where to |the )?)(?:create |add |start |open )?(?:a )?new (?:note|tab)(?: button)?(?: in (?:notes|notepad))?\z").Success)
                return new InboxStep {Op=InboxOp.Point,Notes=true};
            if(Instruction(text,@"\A(?:click|press) (?:it|that|that button)\z").Success) return new InboxStep {Op=InboxOp.Click,Notes=true};
            var expr=Instruction(text,@"\A(?:calculate|compute|work out) (.+?)(?: (?:in|using) (?:the )?calculator)?\z");
            if(expr.Success && CalculatorActions.CanParse(expr.Groups[1].Value))
                return new InboxStep {Op=InboxOp.Compute,Expression=expr.Groups[1].Value};
            return null;
        }
        bool AppConversation(string command) {
            if(Instruction(command.Trim(),@"\A(?:what (?:was done|did you do|have you done)|recap)(?: so far)?[?.!]*\z").Success && appEffects.Count>0) {
                ClearNotePointer();
                Reply("Verified app actions: "+String.Join(" ",appEffects));
                return true;
            }
            var steps=Regex.Split(command.Trim(),@"(?:,?\s+(?:and then|then|and)\s+|,\s+)",RegexOptions.IgnoreCase,TimeSpan.FromMilliseconds(100))
                .Select(ParseInbox).ToArray();
            if(steps.Length>MaxSteps || steps.Any(s=>s==null)) { ClearNotePointer(); return false; }
            if(steps.Any(s=>s.Op==InboxOp.Click) && (steps.Length!=1 || notePointer==null)) {
                DesktopClarify("Ask where to create a note first, then say “click it”.");return true;
            }
            if(steps[0].Op!=InboxOp.Click) ClearNotePointer();
            if(steps.Length>1 && steps.Any(s=>s.Op==InboxOp.Point)) {
                DesktopClarify("Ask me to point to the button in a separate step.");return true;
            }
            Silence();
            response.Clear();
            var stamp=DesktopWindow.LastInput();
            if(!stamp.HasValue) { DesktopEnd("Cannot verify input.");return true; }
            RunWithSpeechInterruption(()=>RunInbox(steps,0,stamp.Value,new List<string>()));
            return true;
        }
        void RunInbox(InboxStep[] steps,int index,uint stamp,List<string> results) {
            if(!VisibleSession() || DesktopWindow.LastInput()!=stamp) { DesktopEnd("Input changed. Workflow stopped.");return; }
            if(index==steps.Length) {
                DesktopEnd("Workflow complete");
                Reply(String.Join(" ",results));
                return;
            }
            var step=steps[index];
            var existing=step.Notes?noteTarget:calculationTarget;
            if(existing!=null && !existing.Valid()) {
                ClearNotePointer();
                if(step.Notes) noteTarget=null; else calculationTarget=null;
                DesktopEnd(Lost);return;
            }
            Action<IntPtr> bind=h=>{
                var target=windows.Items.Cast<DesktopWindow>().FirstOrDefault(w=>w.Handle==h && w.Valid());
                if(target==null) {
                    target=DesktopWindow.BindInbox(h,windows.Items.Count+1);
                    windows.Items.Add(target);
                }
                if(step.Notes) noteTarget=target; else calculationTarget=target;
                ExecuteInbox(target,steps,index,stamp,results);
            };
            if(existing!=null) { ExecuteInbox(existing,steps,index,stamp,results);return; }
            if(windows.Items.Count>=8) { DesktopEnd("Clear windows before adding more.");return; }
            try {
                bool launchingNote=step.Notes && step.Op==InboxOp.Open;
                var candidate=launchingNote?IntPtr.Zero:DesktopWindow.FindInbox(step.Notes);
                if(candidate!=IntPtr.Zero) { bind(candidate);return; }
                if(step.Op!=InboxOp.Open && step.Op!=InboxOp.Compute) { DesktopEnd("Open the app first.");return; }
                InvalidateDesktop();
                Change(Stage.Working,step.Notes?"Opening Notepad…":"Opening Calculator…");
                if(DesktopWindow.LastInput()!=stamp) { DesktopEnd("Input changed. Workflow stopped.");return; }
                var prior=step.Notes?DesktopWindow.NotepadWindows():null;
                uint activation=0;
                if(step.Notes) activation=DesktopWindow.LaunchNotepad();
                else using(Process.Start(new ProcessStartInfo(Path.Combine(Environment.SystemDirectory,"calc.exe")) {UseShellExecute=false})) {}
                var timer=Stopwatch.StartNew();
                var stable=Stopwatch.StartNew();
                string previous=null;
                Tick(delegate {
                    if(!VisibleSession() || DesktopWindow.LastInput()!=stamp || timer.ElapsedMilliseconds>8500) { DesktopEnd(Lost);return; }
                    var current=step.Notes?DesktopWindow.ActivatedNotepad(prior,activation):DesktopWindow.GetForegroundWindow();
                    if(step.Notes) {
                        // Startup can foreground Notepad before the restored caption is ready.
                        string identity=current==IntPtr.Zero?null:DesktopWindow.InboxIdentity(current);
                        if(identity!=previous) { previous=identity;stable.Restart(); }
                        if(identity==null || stable.ElapsedMilliseconds<650) return;
                    }
                    try {
                        if(current!=IntPtr.Zero && (step.Notes || DesktopWindow.InboxApp(current,false))) bind(current);
                    } catch(Exception) { DesktopEnd(Lost); }
                });
            } catch(Exception) { DesktopEnd("Select one available Windows app window."); }
        }
        void ExecuteInbox(DesktopWindow target,InboxStep[] steps,int index,uint stamp,List<string> results) {
            var step=steps[index];
            var pointer=notePointer;
            bool click=step.Op==InboxOp.Click;
            bool openNote=step.Notes && step.Op==InboxOp.Open;
            if((click || step.Op==InboxOp.Point) && !target.Current() && !DesktopWindow.ComposerInFront()) {
                ClearNotePointer();
                DesktopEnd("Bring the intended window to the front first.");return;
            }
            if(click) notePointer=null;
            OnWindow(target,active=>{
                if(!active() || !DesktopWindow.InboxApp(target.Handle,step.Notes)) throw new InvalidOperationException();
                switch(step.Op) {
                    case InboxOp.Compute:
                    case InboxOp.Clear:
                        bool unchanged;
                        string value=CalculatorActions.Run(target.Handle,step.Expression,()=>!active(),out unchanged);
                        if(unchanged) return "Calculator was already clear.";
                        return step.Op==InboxOp.Clear?"Cleared Calculator to "+value+".":"Result is "+value+".";
                    case InboxOp.Maximize:
                    case InboxOp.Restore:
                        return ResizeWindow(target.Handle,step.Op==InboxOp.Maximize,active)+(step.Notes?" Notepad.":" Calculator.");
                    case InboxOp.Point:
                        var mark=NoteActions.Point(target,active);
                        Dispatcher.Invoke(new Action(delegate { if(active()) notePointer=mark; else mark.Dispose(); }));
                        return "The arrow points to New tab in Notepad.";
                    case InboxOp.Click: return pointer.Click(active);
                    default:
                        if(!openNote) return "Opened Calculator.";
                        NoteActions.CreateBlank(target,active);
                        return "Opened a blank tab in Notepad.";
                }
            },message=>{
                if((click || openNote) && !target.Valid()) {
                    int slot=windows.Items.IndexOf(target);
                    try {
                        if(slot<0 || !target.CurrentIdentity() || !DesktopWindow.InboxApp(target.Handle,true))
                            throw new InvalidOperationException();
                        var replacement=DesktopWindow.BindInbox(target.Handle,slot+1);
                        windows.Items[slot]=replacement;
                        if(navigationWindow==target) navigationWindow=replacement;
                        if(backWindow==target) backWindow=replacement;
                        target.Dispose();
                        noteTarget=target=replacement;
                    } catch(Exception) { DesktopEnd(Lost);return; }
                }
                windows.SelectedItem=target;
                RememberNavigation(target);
                results.Add(message);
                if(appEffects.Count>=MaxSteps) appEffects.Dequeue();
                appEffects.Enqueue(message);
                RunInbox(steps,index+1,stamp,results);
            },true,stamp,click || openNote);
        }
    }
}
