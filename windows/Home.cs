using System;
using System.Globalization;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GoogleSync {
        // This report contains counters only. Local previews use a separate path.
        internal static Map HomeUsage(Map state,out int speed) {
            // Settings requires the listener. Keep totals available when
            // stopped without guessing the user's typing speed.
            speed=0;
            try {
                foreach(Map item in (object[])Settings()["settings"]) {
                    if(Bridge.Text(item,"key")=="typing_wpm" && Numeric("typing_wpm",Bridge.Get(item,"value")))
                        speed=Convert.ToInt32(item["value"]);
                }
            } catch(SyncError) {}
            var delta=HostReport(String.Format(CultureInfo.InvariantCulture,"flow-usage {0} {1}",
                Convert.ToInt64(Bridge.Get(state,"usageSince")),Convert.ToInt64(Bridge.Get(state,"usageId"))));
            return AccumulateUsage(state,delta);
        }
    }

    internal sealed partial class GooglePane {
        // This device's local counters are independent of every Google account.
        // Hold a separate mutex while waiting for the host so sync can continue.
        internal Map LocalCounts(out int speed) {
            RecentHistory.RequireProfile();
            const string key="home-counts-v1";
            using(var mutex=new Mutex(false,LockName+"-home")) {
                try { if(!mutex.WaitOne(0)) throw new InvalidOperationException(); }
                catch(AbandonedMutexException) {}
                try {
                    var state=isolated ? new Map() : Load(key) ?? new Map();
                    var previous=GoogleDrive.Json(state);
                    var usage=new Map(GoogleSync.HomeUsage(state,out speed));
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
        readonly StackPanel local=new StackPanel(), account=new StackPanel();
        readonly RecentHistoryView recent=new RecentHistoryView();
        readonly TextBlock status=Kit.Label("");
        readonly Button refresh;
        AccuracyWindow test;
        internal HomePane(GooglePane google) {
            this.google=google;
            VerticalScrollBarVisibility=ScrollBarVisibility.Auto;
            var panel=new StackPanel {Margin=new Thickness(16)};
            Content=panel;
            refresh=Kit.Btn("Refresh usage",delegate { Refresh(); recent.Reload(); });
            panel.Children.Add(Kit.Row(Kit.Label("Dictation overview",24,true),refresh));
            panel.Children.Add(status);
            var lab=new CheckBox {Content="Voice accuracy lab on this PC",Margin=new Thickness(4),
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
            panel.Children.Add(Kit.Row(lab,start));
            panel.Children.Add(local);
            panel.Children.Add(account);
            panel.Children.Add(recent);
            panel.Children.Add(Kit.Label("Home counts completed dictations from retained History when it refreshes. Turning History off pauses new counts. Encrypted totals stay on this PC after History expires."));
            panel.Children.Add(Kit.Label("Google sync separately combines totals across devices. The two views overlap. Neither includes recordings or transcript text."));
            Loaded+=delegate { Refresh(); timer.Start(); };
            Unloaded+=delegate { timer.Stop(); if(test!=null && test.IsVisible) test.Close(); local.Children.Clear(); account.Children.Clear(); };
            timer.Tick+=delegate { Refresh(); recent.Reload(); };
            google.TotalsUpdated+=delegate { if(IsLoaded && test==null) Refresh(); };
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
        static void ShowCounts(StackPanel panel,string title,string[] counts) {
            panel.Children.Clear();
            panel.Children.Add(Kit.Label(title,17,true));
            var row=new WrapPanel();
            for(int i=0;i<4;i++) row.Children.Add(new Border {
                Background=Kit.Color("#E4F3EE"),Margin=new Thickness(4),CornerRadius=new CornerRadius(7),
                Padding=new Thickness(10,6,10,6),Child=Kit.Label(counts[i],16,true)});
            panel.Children.Add(row);
            panel.Children.Add(Kit.Label(counts[4]));
            if(counts[5].Length>0) panel.Children.Add(Kit.Label(counts[5],15,true));
        }
        async void Refresh() {
            if(!refresh.IsEnabled) return;
            refresh.IsEnabled=false;
            status.Text="Updating usage…";
            account.Children.Clear();
            try {
                int speed=0;
                var usage=await Task.Run(()=>google.LocalCounts(out speed));
                if(!IsLoaded) return;
                ShowCounts(local,"This PC",Summary(usage,speed,false));
                status.Text="Updated "+DateTime.Now.ToShortTimeString();
                try {
                    var totals=google.AccountCounts();
                    if(totals!=null) ShowCounts(account,"Across devices at last sync",Summary(totals,speed,true));
                    else account.Children.Add(Kit.Label("Check Google sync for account totals."));
                } catch(Exception) { account.Children.Add(Kit.Label("Account totals unavailable. Refresh after sync finishes.")); }
            } catch(Exception) {
                status.Text="Could not update usage. Check Flow Voice and try again.";
            } finally { refresh.IsEnabled=true; }
        }
    }
}
