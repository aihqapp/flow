using System;
using System.Globalization;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Threading;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GoogleSync {
        // This report contains counters only. Local previews use a separate path.
        internal static Map HomeUsage(Map state,out int speed,out string shortcut,out string trigger) {
            // Settings requires the listener. Keep totals available when
            // stopped without guessing the user's typing speed.
            speed=0;
            shortcut="";
            string mode="";
            bool doubleTapLock=false, doubleTapOnly=false;
            try {
                foreach(Map item in (object[])Settings()["settings"]) {
                    switch(Bridge.Text(item,"key")) {
                    case "typing_wpm":
                        if(Numeric("typing_wpm",Bridge.Get(item,"value"))) speed=Convert.ToInt32(item["value"]);
                        break;
                    case "dictation_hotkey": shortcut=Bridge.Text(item,"value"); break;
                    case "shortcut_mode": mode=Bridge.Text(item,"value"); break;
                    case "double_tap_lock": doubleTapLock=Object.Equals(Bridge.Get(item,"value"),true); break;
                    case "double_tap_only": doubleTapOnly=Object.Equals(Bridge.Get(item,"value"),true); break;
                    }
                }
            } catch(SyncError) {}
            trigger=mode=="toggle" ? "Tap" : doubleTapLock && doubleTapOnly ? "Double-tap" : "Hold";
            var delta=HostReport(String.Format(CultureInfo.InvariantCulture,"flow-usage {0} {1}",
                Convert.ToInt64(Bridge.Get(state,"usageSince")),Convert.ToInt64(Bridge.Get(state,"usageId"))));
            return AccumulateUsage(state,delta);
        }
    }

    internal sealed partial class GooglePane {
        // This device's local counters are independent of every Google account.
        // Hold a separate mutex while waiting for the host so sync can continue.
        internal Map LocalCounts(out int speed,out string shortcut,out string trigger) {
            RecentHistory.RequireProfile();
            const string key="home-counts-v1";
            using(var mutex=new Mutex(false,LockName+"-home")) {
                try { if(!mutex.WaitOne(0)) throw new InvalidOperationException(); }
                catch(AbandonedMutexException) {}
                try {
                    var state=isolated ? new Map() : Load(key) ?? new Map();
                    var previous=GoogleDrive.Json(state);
                    var usage=new Map(GoogleSync.HomeUsage(state,out speed,out shortcut,out trigger));
                    var score=LocalAccuracy();
                    if(score!=null) usage["accuracy"]=score;
                    if(!isolated && previous!=GoogleDrive.Json(state)) Save(key,state);
                    return usage;
                } finally { mutex.ReleaseMutex(); }
            }
        }
        internal Map AccountCounts() {
            if(isolated || verified==null || !linked || work!=null) return null;
            Map totals=null;
            Exclusive(()=>{
                var session=GoogleVault.Load();
                if(session==null || Identity(session)!=verified) return;
                var state=Load(verified);
                if(state!=null) totals=(Map)Bridge.Get(state,"usage");
            });
            return totals;
        }
    }

    internal sealed class HomePane : ScrollViewer {
        readonly GooglePane google;
        readonly DispatcherTimer timer=new DispatcherTimer {Interval=TimeSpan.FromMinutes(1)};
        readonly StackPanel local=new StackPanel(), account=new StackPanel(), feed=new StackPanel(), overview=new StackPanel();
        readonly RecentHistoryView recent=new RecentHistoryView();
        readonly TextBlock status=HomeText("",12), date=HomeText("",15);
        readonly TextBlock instruction=HomeText("Use your dictation shortcut to speak and paste.");
        readonly TextBlock reading=HomeText("",13);
        readonly Grid columns=new Grid();
        readonly Button refresh;
        AccuracyWindow test;
        internal Action ViewHistory;
        internal Action<string> TransformPreview { get { return recent.TransformPreview; } set { recent.TransformPreview=value; } }

        internal Action SetupRequested;
        internal HomePane(GooglePane google,Action appearance,Action sync) {
            this.google=google;
            VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
            HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled;
            var panel=new StackPanel {Margin=new Thickness(16,10,16,20)};
            Content=panel;

            var history=Kit.Btn("View History",()=>{
                if(ViewHistory!=null) ViewHistory();
                else recent.FocusSearch();
            });
            var header=new DockPanel {LastChildFill=true};
            foreach(var action in new[]{Kit.Btn("\uE77B",sync),Kit.Btn("\uE706",appearance)}) {
                action.FontFamily=new FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets");
                action.ToolTip=(string)action.Content=="\uE77B"?"Account and sync":"Appearance";
                AutomationProperties.SetName(action,(string)action.ToolTip);
                action.Background=action.BorderBrush=Brushes.Transparent;
                DockPanel.SetDock(action,Dock.Right);
                header.Children.Add(action);
            }
            var setup=Kit.Btn("Set up",()=>{ if(SetupRequested!=null) SetupRequested(); });
            AutomationProperties.SetName(setup,"Finish setting up this PC");
            DockPanel.SetDock(setup,Dock.Right);
            header.Children.Add(setup);
            DockPanel.SetDock(history,Dock.Right);
            header.Children.Add(history);
            header.Children.Add(Heading("Home",18));
            panel.Children.Add(header);
            panel.Children.Add(new Border { Height=1, Background=Kit.Color("#E4E2EC"), Margin=new Thickness(0,9,0,18) });

            panel.Children.Add(Heading("Welcome back!",26));
            date.Margin=new Thickness(0,4,0,24);
            panel.Children.Add(date);

            columns.ColumnDefinitions.Add(new ColumnDefinition());
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            columns.RowDefinitions.Add(new RowDefinition {Height=GridLength.Auto});
            columns.RowDefinitions.Add(new RowDefinition {Height=GridLength.Auto});
            columns.Children.Add(feed);
            columns.Children.Add(overview);
            columns.SizeChanged+=delegate { ArrangeColumns(); };
            ArrangeColumns();
            panel.Children.Add(columns);

            var hintBody=new DockPanel {LastChildFill=true};
            var microphone=Icon("\uE720",17);
            microphone.Margin=new Thickness(0,0,10,0);
            DockPanel.SetDock(microphone,Dock.Left);
            hintBody.Children.Add(microphone);
            var hint=Card(hintBody,new Thickness(13,8,8,8));
            var dismiss=Kit.Btn("×",()=>{
                hint.Visibility=Visibility.Collapsed;
                Kit.Save("home-hide-shortcut-tip","enabled");
            });
            AutomationProperties.SetName(dismiss,"Dismiss dictation tip");
            dismiss.ToolTip="Dismiss dictation tip";
            dismiss.Background=Kit.Color("#F6F6F9");
            dismiss.BorderThickness=new Thickness(0);
            dismiss.Padding=new Thickness(8,3,8,3);
            dismiss.FontSize=16;
            DockPanel.SetDock(dismiss,Dock.Right);
            hintBody.Children.Add(dismiss);
            instruction.Foreground=Kit.Color("#242133");
            hintBody.Children.Add(instruction);
            hint.Margin=new Thickness(0,0,0,20);
            if(Kit.Load("home-hide-shortcut-tip")=="enabled") hint.Visibility=Visibility.Collapsed;
            feed.Children.Add(hint);
            feed.Children.Add(recent);

            var privacy=new TextBlock {
                Text="Usage totals stay encrypted on this PC after History expires. Turning History off pauses new counts. Google sync can combine totals and the latest saved reading score across devices. Your recordings and transcript text stay on this PC.",
                TextWrapping=TextWrapping.Wrap, Foreground=Kit.Color("#575367"), FontSize=13,
                Margin=new Thickness(0,7,0,0)
            };
            var summary=new StackPanel();
            AutomationProperties.SetName(summary,"This PC");
            summary.Children.Add(local);
            local.Children.Add(HomeText("Updating usage…",13));
            summary.Children.Add(new Border {Height=1,Background=Kit.Color("#E4E2EC"),Margin=new Thickness(0,3,0,9)});
            var privacySection=new Expander {Header="Privacy",Content=privacy,IsExpanded=false};
            summary.Children.Add(privacySection);
            overview.Children.Add(Card(summary,new Thickness(17,15,17,16)));

            var accountSection=new Expander {
                Header="Across devices at last sync",Content=account,Margin=new Thickness(0,10,0,0)
            };
            overview.Children.Add(Card(accountSection,new Thickness(15,10,15,10)));

            refresh=Kit.Btn("Refresh usage",delegate { Refresh(); recent.Reload(); });
            var update=new WrapPanel {Margin=new Thickness(0,12,0,9)};
            status.Margin=new Thickness(7,4,0,4);
            update.Children.Add(refresh);
            update.Children.Add(status);
            overview.Children.Add(update);

            var lab=new CheckBox {Content="Voice accuracy lab on this PC",Margin=new Thickness(0,0,12,0),
                IsChecked=Kit.Load("accuracy-lab")=="enabled"};
            var start=Kit.Btn("Test voice accuracy",()=>{
                timer.Stop();
                test=new AccuracyWindow(google.SaveAccuracy) {Owner=Window.GetWindow(this)};
                try { test.ShowDialog(); } finally {
                    test=null;
                    if(IsLoaded) { Refresh(); timer.Start(); }
                }
            });
            start.IsEnabled=lab.IsChecked==true;
            lab.Click+=delegate {
                start.IsEnabled=lab.IsChecked==true;
                Kit.Save("accuracy-lab",start.IsEnabled?"enabled":"disabled");
            };
            var labContent=new StackPanel {Margin=new Thickness(0,7,0,0)};
            lab.VerticalAlignment=VerticalAlignment.Center;
            var labActions=new WrapPanel();
            labActions.Children.Add(lab);
            labActions.Children.Add(start);
            labContent.Children.Add(labActions);
            reading.Margin=new Thickness(0,5,0,0);
            labContent.Children.Add(reading);
            var accuracy=new Expander {
                Header="Voice accuracy",Content=labContent,IsExpanded=lab.IsChecked==true
            };
            var labCard=Card(accuracy,new Thickness(15,10,15,10));
            overview.Children.Add(labCard);

            Loaded+=delegate { Refresh(); timer.Start(); };
            Unloaded+=delegate {
                timer.Stop();
                if(test!=null && test.IsVisible) test.Close();
                local.Children.Clear();
                account.Children.Clear();
                reading.Text="";
            };
            timer.Tick+=delegate { Refresh(); recent.Reload(); };
            google.TotalsUpdated+=delegate { if(IsLoaded && test==null) Refresh(); };
        }

        void ArrangeColumns() {
            bool wide=columns.ActualWidth>=575;
            columns.ColumnDefinitions[1].Width=wide ? new GridLength(224) : new GridLength(0);
            feed.Margin=wide ? new Thickness(0,0,23,0) : new Thickness(0,0,0,14);
            Grid.SetColumn(overview,wide ? 1 : 0);
            Grid.SetRow(overview,wide ? 0 : 1);
        }

        internal static Border Card(UIElement content,Thickness padding) {
            return new Border {
                CornerRadius=new CornerRadius(13), Background=Kit.Color("#F6F6F9"),
                BorderBrush=Kit.Color("#E4E2EC"), BorderThickness=new Thickness(1),
                Child=content, Padding=padding
            };
        }

        internal static TextBlock HomeText(string text,double size=14) {
            return new TextBlock {
                Text=text, FontSize=size, Foreground=Kit.Color("#575367"),
                VerticalAlignment=VerticalAlignment.Center, TextWrapping=TextWrapping.Wrap
            };
        }

        internal static TextBlock Heading(string title,double size) {
            var text=HomeText(title,size);
            text.Foreground=Kit.Color("#242133");
            text.FontWeight=FontWeights.SemiBold;
            AutomationProperties.SetHeadingLevel(text, size>=20 ? AutomationHeadingLevel.Level1 : AutomationHeadingLevel.Level2);
            return text;
        }

        internal static TextBlock Icon(string glyph,double size) {
            var icon=HomeText(glyph,size);
            icon.FontFamily=new FontFamily("Segoe MDL2 Assets");
            icon.Foreground=Kit.Color("#6654C8");
            return icon;
        }

        // The portable settings schema calls Windows Alt and Win Option and
        // Command. Preserve left/right specificity without changing the binding.
        internal static string WindowsShortcut(string shortcut) {
            return String.Join(" + ",Array.ConvertAll(shortcut.Split('+'),part=>{
                string token=part.Trim().ToLowerInvariant();
                string side=token.StartsWith("left-",StringComparison.Ordinal) ? "Left " :
                    token.StartsWith("right-",StringComparison.Ordinal) ? "Right " : "";
                if(side.Length>0) token=token.Substring(side.Length);
                switch(token) {
                    case "control": token="Ctrl"; break;
                    case "option": token="Alt"; break;
                    case "shift": token="Shift"; break;
                    case "command": token="Win"; break;
                    case "space": token="Space"; break;
                    case "fn": token="Fn"; break;
                    default: token=token.ToUpperInvariant(); break;
                }
                return side+token;
            }));
        }

        void ShowShortcut(string shortcut,string trigger) {
            instruction.Inlines.Clear();
            if(String.IsNullOrWhiteSpace(shortcut) || shortcut=="none") {
                instruction.Text="Check your dictation shortcut in Flow Voice settings.";
                return;
            }
            instruction.Inlines.Add(new Run(trigger+" "));
            instruction.Inlines.Add(new Run(WindowsShortcut(shortcut)) {
                Background=Kit.Color("#EAE6FA"),Foreground=Kit.Color("#4F3DA6"),FontWeight=FontWeights.SemiBold
            });
            instruction.Inlines.Add(new Run(trigger=="Hold"
                ? " to dictate. Release to paste." : " to dictate. Tap again to paste."));
        }
        static string Duration(long ms) {
            long seconds=ms/1000;
            if(seconds<60) return seconds+" sec";
            return seconds<3600 ? seconds/60+" min" : seconds/3600+" hr "+seconds%3600/60+" min";
        }
        internal static string[] Summary(Map data,int speed,bool synced) {
            var total=synced ? data : (Map)data["total"];
            long words=Convert.ToInt64(total["words"]), audio=Convert.ToInt64(total["audioMs"]);
            long day=(DateTime.Today-new DateTime(1970,1,1)).Days;
            long today=day!=Convert.ToInt64(data["day"]) ? 0 :
                Convert.ToInt64(synced ? data["today"] : ((Map)data["today"])["words"]);
            var saved=speed==0 ? "Start Flow Voice to estimate time saved." :
                Duration(Math.Max(0L,checked(words*60000L)/speed-audio))+" estimated time saved at "+speed+" typed words per minute";
            var score=Bridge.Get(data,"accuracy") as Map;
            var accuracy=score==null ? "" : "Latest reading · "+Convert.ToInt32(score["percent"])+"% · "+
                DateTimeOffset.FromUnixTimeMilliseconds(Convert.ToInt64(score["measuredAt"])).LocalDateTime.ToString("g");
            return new[]{today.ToString("N0")+" words today",words.ToString("N0")+" total words",
                Convert.ToInt64(total["dictations"]).ToString("N0")+" dictations",Duration(audio)+" recorded",
                saved,accuracy};
        }
        void ShowMetric(string value,string label,string help=null) {
            var row=new WrapPanel {Margin=new Thickness(0,0,0,8),ToolTip=help};
            var number=HomeText(value,value.Length>9 ? 22 : 29);
            number.FontFamily=new FontFamily("Georgia");
            number.Foreground=Kit.Color("#242133");
            number.Margin=new Thickness(0,0,8,0);
            row.Children.Add(number);
            row.Children.Add(HomeText(label,13));
            local.Children.Add(row);
        }

        void ShowSavings(Map count,int speed,string period) {
            if(speed==0) {
                ShowMetric("—","time saved "+period,"Start Flow Voice to use your configured typing speed.");
                return;
            }
            long ms=Math.Max(0L,checked(Convert.ToInt64(count["words"])*60000L)/speed
                -Convert.ToInt64(count["audioMs"]));
            long minutes=(ms+30000)/60000;
            string value=minutes>=90 ? (minutes/60.0).ToString("N1")
                : minutes==0 && ms>0 ? "<1" : minutes.ToString("N0");
            ShowMetric(value,(minutes>=90 ? "hrs" : "min")+" saved "+period,
                "Estimated typing time at "+speed+" words per minute minus recorded time.");
        }

        void ShowLocal(Map usage,int speed) {
            var total=(Map)usage["total"];
            long day=(DateTime.Today-new DateTime(1970,1,1)).Days;
            var today=day==Convert.ToInt64(usage["day"]) ? (Map)usage["today"]
                : new Map {{"words",0},{"audioMs",0},{"dictations",0}};
            local.Children.Clear();
            ShowMetric(Convert.ToInt64(total["words"]).ToString("N0"),"total words");
            ShowSavings(total,speed,"total");
            ShowMetric(Convert.ToInt64(today["words"]).ToString("N0"),"words today");
            ShowSavings(today,speed,"today");
            var counts=Summary(usage,speed,false);
            var detail=HomeText(counts[2]+" · "+counts[3],12);
            detail.Margin=new Thickness(0,0,0,6);
            local.Children.Add(detail);
            recent.SetTodayCount(Convert.ToInt64(today["dictations"]));
            reading.Text=counts[5];
        }

        void ShowAccount(Map totals,int speed) {
            account.Children.Clear();
            if(totals==null) {
                var empty=HomeText("Check Google sync for account totals.",13);
                empty.Margin=new Thickness(0,7,0,0);
                account.Children.Add(empty);
                return;
            }
            var counts=Summary(totals,speed,true);
            var lines=new[] { counts[1]+" · "+counts[0], counts[2]+" · "+counts[3], counts[4], counts[5],
                "These totals can include usage from this PC." };
            foreach(string line in lines) {
                if(line.Length==0) continue;
                var text=HomeText(line,13);
                text.Margin=new Thickness(0,6,0,0);
                account.Children.Add(text);
            }
        }

        async void Refresh() {
            if(!refresh.IsEnabled) return;
            refresh.IsEnabled=false;
            date.Text=DateTime.Today.ToString("dddd d MMMM");
            status.Text="Updating usage…";
            account.Children.Clear();
            try {
                int speed=0;
                string shortcut="", trigger="";
                var usage=await Task.Run(()=>google.LocalCounts(out speed,out shortcut,out trigger));
                if(!IsLoaded) return;
                ShowLocal(usage,speed);
                ShowShortcut(shortcut,trigger);
                status.Text="Updated "+DateTime.Now.ToShortTimeString();
                try {
                    ShowAccount(google.AccountCounts(),speed);
                } catch(Exception) {
                    account.Children.Clear();
                    account.Children.Add(HomeText("Account totals unavailable. Refresh after sync finishes.",13));
                }
            } catch(Exception) {
                status.Text="Could not update usage. Check Flow Voice and try again.";
                if(local.Children.Count==0 || local.Children.Count==1) {
                    local.Children.Clear();
                    local.Children.Add(HomeText("Usage totals are unavailable.",13));
                }
            } finally { refresh.IsEnabled=true; }
        }
    }
}
