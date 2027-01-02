using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    internal sealed partial class GoogleSync {
        internal static void ValidatePrompt(string name,string body) {
            Preference("prompt/"+name,new Map {{"choice",new Map {{"_0",body}}}});
        }
        internal static Map Totals(Dictionary<string,Map> records) {
            // Only disjoint sources are additive. A Mac may replay a recovered
            // checkpoint from a second installation with the same source.
            var copies=records.Values.Select(r=>(Map)Bridge.Get(r,"usage")).Where(x=>x!=null);
            var today=(long)(DateTime.Today-new DateTime(1970,1,1)).TotalDays;
            long words=0, dictations=0, audio=0, daily=0;
            foreach(var group in copies.GroupBy(c=>(string)c["source"])) {
                var best=group.Select(c=>(Map)c["total"]).OrderByDescending(c=>Convert.ToInt64(c["dictations"])).First();
                words+=Convert.ToInt64(best["words"]);
                dictations+=Convert.ToInt64(best["dictations"]);
                audio+=Convert.ToInt64(best["audioMs"]);
                var recent=group.OrderByDescending(c=>Convert.ToInt64(c["day"]))
                    .ThenByDescending(c=>Convert.ToInt64(((Map)c["today"])["dictations"])).First();
                if(Convert.ToInt64(recent["day"])==today) daily+=Convert.ToInt64(((Map)recent["today"])["words"]);
            }
            var legacy=records.Values.Select(r=>(Map)Bridge.Get(r,"oldFlowV1")).Where(x=>x!=null)
                .Select(c=>Tuple.Create(Convert.ToInt64(c["words"]),Convert.ToInt64(c["audioMs"]))).Distinct().ToArray();
            Check(legacy.Length<=1);
            if(legacy.Length==1) { words+=legacy[0].Item1; audio+=legacy[0].Item2; }
            var totals=new Map {{"words",words},{"audioMs",audio},{"dictations",dictations},{"day",today},{"today",daily}};
            Map accuracy=null;
            foreach(var copy in copies) accuracy=LatestAccuracy(accuracy,(Map)Bridge.Get(copy,"accuracy"));
            if(accuracy!=null) totals["accuracy"]=ScoreOnly(accuracy);
            return totals;
        }
    }
    internal sealed partial class GooglePane {
        readonly Button library;
        void Library() {
            if(isolated || work!=null || verified==null || !linked) return;
            var key=verified;
            timer.Stop();
            try {
                Map state=null;
                Exclusive(()=>{
                    if(Identity(GoogleVault.Load())!=key) throw new InvalidOperationException();
                    state=Load(key);
                });
                if(state==null || !state.ContainsKey("prompts")) {
                    Kit.ShowError("Enable sync once to download this account’s library.");
                    return;
                }
                var stored=(Map)state["prompts"];
                var prompts=new Map(stored);
                var panel=new StackPanel { Margin=new Thickness(14) };
                var dialog=new Window { Title="Synced prompts and usage", Owner=Window.GetWindow(this),
                    Width=540, Height=550, MinWidth=420, MinHeight=350, WindowStartupLocation=WindowStartupLocation.CenterOwner,
                    Content=new ScrollViewer { Content=panel,VerticalScrollBarVisibility=ScrollBarVisibility.Auto } };
                var usage=(Map)state["usage"];
                long today=(long)(DateTime.Today-new DateTime(1970,1,1)).TotalDays;
                panel.Children.Add(Kit.Label("Usage across devices at last sync",17,true));
                panel.Children.Add(Kit.Label(usage["words"]+" words · "+usage["dictations"]+" dictations · "+
                    (Convert.ToInt64(usage["audioMs"])/60000)+" recorded minutes · "+
                    (Convert.ToInt64(usage["day"])==today ? usage["today"] : 0)+" words today"));
                panel.Children.Add(Kit.Label("Transform prompts",17,true));
                panel.Children.Add(Kit.Label("Select a prompt to view or edit it. Use a new name to create one. Saved edits and deletions transfer when sync is enabled."));
                var list=new ListBox { Height=95,ItemsSource=prompts.Keys.OrderBy(n=>n) };
                var name=Kit.Field("Prompt name");
                var body=Kit.Field("Prompt text",true); body.Height=130;
                list.SelectionChanged+=delegate {
                    var selected=list.SelectedItem as string;
                    if(selected!=null) { name.Text=selected; body.Text=(string)prompts[selected]; }
                };
                panel.Children.Add(list); panel.Children.Add(name); panel.Children.Add(body);
                Action<bool> edit=remove=>{
                    var title=name.Text;
                    if(remove && !prompts.ContainsKey(title)) return;
                    if(!remove) {
                        try { GoogleSync.ValidatePrompt(title,body.Text); }
                        catch(Exception) { Kit.ShowError("Enter a name up to 48 characters and prompt text up to 8192 UTF-8 bytes."); return; }
                    }
                    if(prompts.ContainsKey(title) && MessageBox.Show(dialog,
                        remove?"Delete this prompt on synced devices?":"Replace this prompt on synced devices?",
                        "Transform prompts",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)!=MessageBoxResult.Yes) return;
                    if(remove) prompts.Remove(title); else prompts[title]=body.Text;
                    dialog.DialogResult=true;
                };
                panel.Children.Add(Kit.Row(Kit.Btn("Save",()=>edit(false),true),Kit.Btn("Delete",()=>edit(true)),Kit.Btn("Close",dialog.Close)));
                panel.Children.Add(Kit.Btn("Try Transform…",()=>TransformPreview.Show(dialog,body.Text)));
                if(dialog.ShowDialog()==true) Exclusive(()=>{
                    if(Identity(GoogleVault.Load())!=key || !GoogleSync.Equal(state,Load(key))) throw new InvalidOperationException();
                    state["prompts"]=prompts;
                    Save(key,state);
                    previous=null;
                    status.Text=syncing ? "Saved locally. Sync pending." : "Saved locally. Enable sync to transfer edits.";
                });
            } catch(Exception) { Kit.ShowError("The account or library changed or is unavailable. Recheck the connection before editing."); }
            finally { if(syncing && linked && work==null) timer.Start(); }
        }
    }
}
