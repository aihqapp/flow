using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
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
        readonly TextBlock count=HomePane.HomeText("",12);
        readonly Button searchButton;
        Window owner;
        int generation;
        long? todayCount;
        RecentHistory snapshot;
        internal Action<string> TransformPreview;
        internal RecentHistoryView() {
            search.MaxLength=160;
            search.IsUndoEnabled=false;
            search.Margin=new Thickness(0,1,0,10);
            search.Visibility=Visibility.Collapsed;
            search.TextChanged+=delegate { Render(); };

            var header=new DockPanel {LastChildFill=true,Margin=new Thickness(0,0,0,9)};
            searchButton=Kit.Btn("",()=>{
                if(search.Visibility==Visibility.Visible) {
                    search.Visibility=Visibility.Collapsed;
                    search.Clear();
                } else FocusSearch();
            });
            searchButton.Content=HomePane.Icon("\uE721",15);
            searchButton.Margin=new Thickness(0);
            searchButton.Padding=new Thickness(8,4,8,4);
            searchButton.ToolTip="Search recent previews";
            AutomationProperties.SetName(searchButton,"Search recent previews");
            DockPanel.SetDock(searchButton,Dock.Right);
            header.Children.Add(searchButton);
            var headings=new WrapPanel {VerticalAlignment=VerticalAlignment.Center};
            headings.Children.Add(HomePane.Heading("Today’s dictations",16));
            count.Margin=new Thickness(9,2,8,0);
            headings.Children.Add(count);
            header.Children.Add(headings);
            Children.Add(header);
            Children.Add(search);
            Children.Add(rows);
            var note=HomePane.HomeText("Up to five previews per day on this PC.",12);
            note.Margin=new Thickness(0,9,0,0);
            Children.Add(note);

            Loaded+=delegate {
                todayCount=null;
                count.Text="";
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

        internal void FocusSearch() {
            search.Visibility=Visibility.Visible;
            if(search.IsEnabled) search.Focus();
        }

        internal void SetTodayCount(long value) {
            todayCount=value;
            if(snapshot!=null) SetCount();
        }

        void SetCount() {
            count.Text=snapshot.Enabled && todayCount.HasValue ? todayCount.Value.ToString("N0")+" today" : "";
        }

        void ShowHistory(object sender,EventArgs e) { Reload(); }
        void HideHistory(object sender,EventArgs e) { Clear(); }
        void Clear() {
            generation++;
            snapshot=null;
            count.Text="";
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
                if(stamp==generation) AddMessage("Recent dictations are unavailable. Refresh usage to try again.");
            }
        }

        void AddMessage(string message) {
            rows.Children.Add(HomePane.Card(HomePane.HomeText(message,13),new Thickness(14,12,14,12)));
        }

        void Render() {
            rows.Children.Clear();
            if(snapshot==null) return;
            SetCount();
            searchButton.IsEnabled=search.IsEnabled=snapshot.Enabled;
            if(!snapshot.Enabled) {
                search.Visibility=Visibility.Collapsed;
                AddMessage("History is off. Turn it on in Flow Voice to see recent dictations.");
                return;
            }
            var term=search.Text.Trim();
            var matches=snapshot.Items.Where(r=>r.Item2.IndexOf(term,StringComparison.CurrentCultureIgnoreCase)>=0);
            var days=matches.GroupBy(r=>r.Item1.Date).ToList();
            if(term.Length==0 && !days.Any(day=>day.Key==DateTime.Today)) AddMessage("No dictation previews today.");
            foreach(var day in days) {
                if(day.Key!=DateTime.Today) {
                    var title=HomePane.Heading(day.Key.ToString("dddd d MMMM"),14);
                    title.Margin=new Thickness(0,15,0,6);
                    rows.Children.Add(title);
                }
                var group=new StackPanel();
                foreach(var item in day) {
                    if(group.Children.Count>0) group.Children.Add(new Border {Height=1,Background=Kit.Color("#E4E2EC")});
                    var row=new DockPanel {LastChildFill=true,Margin=new Thickness(13,9,13,9)};
                    var time=HomePane.HomeText(item.Item1.ToString("t"),12);
                    time.Width=78;
                    DockPanel.SetDock(time,Dock.Left);
                    row.Children.Add(time);
                    if(TransformPreview!=null) {
                        var edit=Kit.Btn("",delegate {
                            if(owner!=null && owner.IsActive && snapshot!=null && snapshot.Items.Contains(item))
                                TransformPreview(item.Item2);
                        });
                        edit.Content=HomePane.Icon("\uE771",14);
                        edit.ToolTip="Open this preview in Transforms";
                        AutomationProperties.SetName(edit,"Transform preview");
                        edit.Padding=new Thickness(5,2,5,2);
                        edit.MinHeight=24;
                        edit.Background=edit.BorderBrush=System.Windows.Media.Brushes.Transparent;
                        DockPanel.SetDock(edit,Dock.Right);
                        row.Children.Add(edit);
                    }
                    var text=HomePane.HomeText(item.Item2);
                    text.Foreground=Kit.Color("#242133");
                    row.Children.Add(text);
                    group.Children.Add(row);
                }
                var card=HomePane.Card(group,new Thickness(0));
                card.Background=Kit.Color("#FFFFFF");
                rows.Children.Add(card);
            }
            if(rows.Children.Count==0) AddMessage("No matching previews.");
        }
    }
}
