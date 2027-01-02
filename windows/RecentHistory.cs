using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    // Local-only excerpts. No shared usage ledger, provider, or clipboard path.
    internal sealed class RecentHistory {
        public readonly List<Tuple<DateTime,string>> Items=new List<Tuple<DateTime,string>>();
        public bool Enabled { get; private set; }
        internal static void RequireProfile() {
            if(!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR")) &&
                String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR")))
                throw new InvalidOperationException("Isolated workspaces require an isolated engine.");
        }
        internal static RecentHistory Decode(string json) {
            var data=(Map)new JavaScriptSerializer { MaxJsonLength=65536 }.DeserializeObject(json);
            var result=new RecentHistory { Enabled=(bool)data["enabled"] };
            if(!result.Enabled) return result;
            var rows=(object[])data["entries"];
            if(rows.Length>20) throw new FormatException();
            foreach(Map row in rows) {
                string text=(string)row["text"];
                if(String.IsNullOrWhiteSpace(text) || text.Length>320 || NativeControls.Sensitive(text)) continue;
                var at=DateTimeOffset.FromUnixTimeMilliseconds(Convert.ToInt64(row["at"]));
                if(at>DateTimeOffset.UtcNow) continue;
                result.Items.Add(Tuple.Create(at.LocalDateTime,Regex.Replace(text.Trim(),@"\s+"," ")));
            }
            return result;
        }
        internal static RecentHistory Load() {
            RequireProfile();
            using(var process=new Process()) {
                process.StartInfo=new ProcessStartInfo(Bridge.Sibling("FlowVoice.exe"),"flow-recent") {
                    UseShellExecute=false, CreateNoWindow=true, RedirectStandardOutput=true,
                    RedirectStandardError=true, StandardOutputEncoding=new UTF8Encoding(false,true)
                };
                process.Start();
                process.BeginErrorReadLine();
                var output=process.StandardOutput.ReadToEndAsync();
                if(!process.WaitForExit(10000)) { process.Kill(); throw new TimeoutException(); }
                if(process.ExitCode!=0) throw new InvalidOperationException();
                return Decode(output.Result);
            }
        }
    }

    internal sealed class RecentHistoryView : StackPanel {
        readonly TextBox search=Kit.Field("Search recent previews");
        readonly StackPanel rows=new StackPanel();
        Window owner;
        int generation;
        RecentHistory snapshot;
        internal RecentHistoryView() {
            search.MaxLength=160;
            search.IsUndoEnabled=false;
            search.TextChanged+=delegate { Render(); };
            Children.Add(Kit.Label("Recent dictations on this PC",17,true));
            Children.Add(search);
            Children.Add(rows);
            Children.Add(Kit.Label("Up to five previews per day. Open History in Flow Voice for the full list."));
            Loaded+=delegate {
                owner=Window.GetWindow(this);
                if(owner==null) return;
                owner.Activated+=ShowHistory;
                owner.Deactivated+=HideHistory;
                Reload();
            };
            Unloaded+=delegate {
                if(owner!=null) {
                    owner.Activated-=ShowHistory;
                    owner.Deactivated-=HideHistory;
                    owner=null;
                }
                Clear();
            };
        }
        void ShowHistory(object sender,EventArgs e) { Reload(); }
        void HideHistory(object sender,EventArgs e) { Clear(); }
        void Clear() {
            generation++;
            snapshot=null;
            search.Clear();
            rows.Children.Clear();
        }
        internal async void Reload() {
            if(owner==null || !owner.IsActive || !IsVisible) { Clear(); return; }
            int stamp=++generation;
            snapshot=null;
            rows.Children.Clear();
            try {
                var value=await Task.Run(()=>RecentHistory.Load());
                if(stamp!=generation || owner==null || !owner.IsActive || !IsVisible) return;
                snapshot=value;
                Render();
            } catch(Exception) {
                if(stamp==generation) rows.Children.Add(Kit.Label("Recent dictations unavailable. Refresh to retry."));
            }
        }
        void Render() {
            rows.Children.Clear();
            if(snapshot==null) return;
            search.IsEnabled=snapshot.Enabled;
            if(!snapshot.Enabled) { rows.Children.Add(Kit.Label("History is off.")); return; }
            var term=search.Text.Trim();
            var matches=snapshot.Items.Where(r=>r.Item2.IndexOf(term,StringComparison.CurrentCultureIgnoreCase)>=0);
            foreach(var day in matches.GroupBy(r=>r.Item1.Date)) {
                rows.Children.Add(Kit.Label(day.Key==DateTime.Today ? "Today" : day.Key.ToString("D"),14,true));
                foreach(var item in day)
                    rows.Children.Add(Kit.Label(item.Item1.ToString("t")+"   "+item.Item2));
            }
            if(rows.Children.Count==0)
                rows.Children.Add(Kit.Label(term.Length==0 ? "No recent previews." : "No matching previews."));
        }
    }
}
