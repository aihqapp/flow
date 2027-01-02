using System;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal static class Setup {
        sealed class Status {
            internal bool Settings, Controller, Project;
            internal bool? KeepRecordings;
            internal string Microphone;
        }

        static Status Inspect(bool permissionsOnly) {
            var state=new Status();
            try { state.Controller=Bridge.Controller.Length>0; }
            catch(System.IO.IOException) { }
            catch(UnauthorizedAccessException) { }
            if(permissionsOnly) return state;
            state.Project=!String.IsNullOrWhiteSpace(Kit.Load("askRepo"));
            if(!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR"))
                && String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR"))) return state;
            try {
                var items=Bridge.Get(GoogleSync.Settings(),"settings") as object[];
                if(items==null) return state;
                state.Settings=true;
                foreach(var item in items.OfType<Map>()) {
                    switch(Bridge.Text(item,"key")) {
                        case "microphone": state.Microphone=Bridge.Text(item,"value"); break;
                        case "labs.keep_recordings": state.KeepRecordings=Bridge.Get(item,"value") as bool?; break;
                    }
                }
            } catch(Exception) { }
            return state;
        }

        internal static void Show(Window owner,Action<string> navigate,bool permissionsOnly) {
            var window=new Window {
                Title=permissionsOnly ? "Computer Use permissions" : "Finish setting up this PC",
                Width=permissionsOnly ? 460 : 600, MinWidth=380,
                MaxHeight=SystemParameters.WorkArea.Height-30, SizeToContent=SizeToContent.Height,
                WindowStartupLocation=WindowStartupLocation.CenterOwner,
                Owner=owner, Background=Kit.Paper, Foreground=Kit.Ink,
                FontFamily=new FontFamily("Segoe UI"), FontSize=14
            };
            var scroll=new ScrollViewer {VerticalScrollBarVisibility=ScrollBarVisibility.Auto};
            window.Content=scroll;
            string nextRoute=null;
            Action<string> go=route=>{
                nextRoute=route;
                window.Close();
            };
            var checking=false;
            Action refresh=null;
            refresh=async delegate {
                if(checking) return;
                checking=true;
                window.Cursor=Cursors.Wait;
                try {
                    var state=await Task.Run(()=>Inspect(permissionsOnly));
                    if(window.IsVisible) scroll.Content=permissionsOnly
                        ? Permissions(state,window.Close,refresh,go)
                        : Checklist(state,window.Close,refresh,go);
                } finally {
                    checking=false;
                    window.Cursor=null;
                }
            };
            // Render the layout immediately while the bounded settings check runs.
            var initial=new Status();
            scroll.Content=permissionsOnly ? Permissions(initial,window.Close,refresh,go)
                : Checklist(initial,window.Close,refresh,go);
            window.Loaded+=delegate { refresh(); };
            window.ShowDialog();
            if(nextRoute!=null && navigate!=null) navigate(nextRoute);
        }

        static FrameworkElement Checklist(Status state,Action close,Action refresh,Action<string> go) {
            var column=new StackPanel {Margin=new Thickness(20)};
            var heading=new DockPanel {Margin=new Thickness(0,0,0,12)};
            var recheck=Kit.Btn("Check again",refresh);
            recheck.Margin=new Thickness(8,0,0,0);
            DockPanel.SetDock(recheck,Dock.Right);
            heading.Children.Add(recheck);
            heading.Children.Add(HomePane.Heading("Finish setting up this PC",17));
            column.Children.Add(heading);
            string microphone=!state.Settings ? "Check the input device and desktop app access in Windows."
                : String.IsNullOrEmpty(state.Microphone) || state.Microphone=="system-default"
                    ? "Uses the Windows default input. Review desktop app access in Windows."
                    : "Selected input: "+state.Microphone+". Review desktop app access in Windows.";
            Section(column,"Dictation",
                Row("Flow Voice",state.Settings ? "Settings are available." : "Check that Flow Voice is running.",state.Settings,"Open General",()=>go("settings")),
                Row("Microphone",microphone,false,"Windows settings",OpenMicrophone),
                Row("Speech model","Check which speech model is installed and selected.",false,"Open Models",()=>go("models")));

            string retention=state.KeepRecordings==true ? "On. Saves future dictation audio for History playback."
                : state.KeepRecordings==false ? "Off. Enable in Labs to play future recordings from History."
                : "Check whether Flow Voice keeps dictation audio for History playback.";
            Section(column,"Recording and desktop access",
                Row("Keep recordings",retention,state.KeepRecordings==true,"Show in Labs",()=>go("labs")),
                Row("Computer Use permissions","Check microphone access and desktop control requirements.",false,"Show details",()=>go("permissions")));
            Section(column,"Optional tools",
                Row("Ask project",state.Project ? "Project selected. Confirm trust in Ask before sending."
                    : "Choose a Git project and AI provider in Ask.",state.Project,"Open Ask",()=>go("ask")),
                Row("Computer Use",state.Controller ? "Bundled controller found. Select a target window to check desktop access."
                    : "Check that the bundled controller is installed.",state.Controller,"Open tools",()=>go("computer")),
                Row("Meetings","Review meeting recording and transcription settings.",false,"Open Meetings",()=>go("meetings")));
            column.Children.Add(Footer(close,null));
            return column;
        }

        static FrameworkElement Permissions(Status state,Action close,Action refresh,Action<string> go) {
            var column=new StackPanel {Margin=new Thickness(24,26,24,20)};
            var title=HomePane.Heading("Computer Use permissions",19);
            title.Margin=new Thickness(0,0,0,16);
            column.Children.Add(title);
            AddNote(column,state.Controller
                ? "Flow Voice found its bundled controller. Choose a target in Computer Use and confirm that Flow can inspect its controls."
                : "Check that the bundled desktop controller is installed, then check again.");
            AddLink(column,"Open Computer Use",()=>go("computer"));
            AddNote(column,"Voice input needs microphone access for desktop apps. Review Windows microphone privacy settings if Flow cannot record.");
            AddLink(column,"Open microphone privacy settings",OpenMicrophone);
            column.Children.Add(Footer(close,refresh));
            return column;
        }

        static void AddNote(Panel panel,string text) {
            var note=Kit.Label(text,14);
            note.Margin=new Thickness(0,0,0,12);
            panel.Children.Add(note);
        }

        static void AddLink(Panel panel,string label,Action open) {
            var text=new TextBlock {Margin=new Thickness(0,0,0,16)};
            var link=new Hyperlink(new Run(label)) {Foreground=Kit.Highlight};
            link.Click+=delegate { open(); };
            text.Inlines.Add(link);
            panel.Children.Add(text);
        }

        static FrameworkElement Footer(Action close,Action refresh) {
            var done=Kit.Btn("Close",close);
            done.IsCancel=true;
            var footer=Kit.Row(done);
            footer.HorizontalAlignment=HorizontalAlignment.Right;
            if(refresh!=null) footer.Children.Add(Kit.Btn("Check again",refresh,true));
            return footer;
        }

        static void Section(Panel parent,string title,params FrameworkElement[] rows) {
            var heading=HomePane.Heading(title,15);
            heading.Margin=new Thickness(0,0,0,8);
            parent.Children.Add(heading);
            var list=new StackPanel();
            foreach(var row in rows) {
                if(list.Children.Count>0)
                    list.Children.Add(new Border {Height=1,Background=Kit.Edge,Margin=new Thickness(36,0,0,0)});
                list.Children.Add(row);
            }
            var frame=HomePane.Card(list,new Thickness(0));
            frame.Margin=new Thickness(0,0,0,14);
            parent.Children.Add(frame);
        }

        static FrameworkElement Row(string title,string details,bool verified,string action,Action click) {
            var panel=new DockPanel {Margin=new Thickness(13,9,11,9)};
            var mark=Kit.Label(verified ? "✓" : "○",15,true);
            mark.Foreground=verified ? Kit.Pair("#087C35","#6ACD88") : Kit.Muted;
            mark.Width=17;
            mark.Margin=new Thickness(0,0,7,0);
            DockPanel.SetDock(mark,Dock.Left);
            panel.Children.Add(mark);
            var button=Kit.Btn(action,click);
            button.Margin=new Thickness(10,0,0,0);
            button.VerticalAlignment=VerticalAlignment.Center;
            DockPanel.SetDock(button,Dock.Right);
            panel.Children.Add(button);
            panel.Children.Add(new StackPanel {Children={
                HomePane.Heading(title,14),HomePane.HomeText(details,13)
            }});
            return panel;
        }

        static void OpenMicrophone() {
            try { Process.Start(new ProcessStartInfo("ms-settings:privacy-microphone") {UseShellExecute=true}); }
            catch(Exception) { Kit.ShowError("Open Windows Settings and look for Microphone under Privacy & security."); }
        }
    }
}
