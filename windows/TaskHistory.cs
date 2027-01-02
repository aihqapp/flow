using System;
using System.Windows;
using System.Windows.Controls;
using System.Web.Script.Serialization;
using Map = System.Collections.Generic.Dictionary<string,object>;

namespace Flow {
    // Use the same private journal, retention policy and redaction as the Mac desktop bridge.
    internal sealed class TaskHistory : Window {
        readonly StackPanel rows=new StackPanel();
        readonly TextBox search=Kit.Field("Search tasks");
        readonly TextBlock status=Kit.Label("",13);
        readonly CheckBox save=new CheckBox {Content="Save tasks on this PC",Foreground=Kit.Ink};
        readonly CheckBox undo=new CheckBox {Content="Remember undo details",Foreground=Kit.Ink};
        readonly ComboBox days=new ComboBox {ItemsSource=new[]{7,30,90},MinWidth=60};
        Session session;
        Map previous;
        string term="";
        bool loading;

        internal TaskHistory(Window owner) {
            Owner=owner; Title="Task history";
            Width=660; Height=520;
            WindowStartupLocation=WindowStartupLocation.CenterOwner;
            Background=Kit.Paper; Foreground=Kit.Ink;
            var panel=new DockPanel {Margin=new Thickness(22)};
            var top=new StackPanel();
            var header=new DockPanel();
            foreach(var b in new[]{Kit.Btn("Done",Close),Kit.Btn("Refresh",List)}) {
                DockPanel.SetDock(b,Dock.Right); header.Children.Add(b);
            }
            header.Children.Add(HomePane.Heading(Title,18));
            top.Children.Add(header);
            var preferences=new DockPanel {Margin=new Thickness(3,15,3,10)};
            var retention=Kit.Row(Kit.Label("Keep for",13),days,Kit.Label("days",13));
            DockPanel.SetDock(retention,Dock.Right);
            preferences.Children.Add(retention);
            preferences.Children.Add(save);
            top.Children.Add(preferences);
            top.Children.Add(Kit.Label("Stores up to 1,000 tasks with plans, decisions and outcomes. Some goals are hidden for privacy. Turning off history or undo clears saved undo details.",13));
            undo.ToolTip="Stores reversible field values and window details on this PC.";
            top.Children.Add(undo);
            var bar=new DockPanel();
            foreach(var b in new[]{Kit.Btn("Clear all…",()=>Delete(null)),Kit.Btn("Search",List)}) {
                DockPanel.SetDock(b,Dock.Right); bar.Children.Add(b);
            }
            search.MaxLength=2000;
            bar.Children.Add(search);
            top.Children.Add(bar);
            top.Children.Add(status);
            DockPanel.SetDock(top,Dock.Top);
            panel.Children.Add(top);
            panel.Children.Add(new ScrollViewer {Content=rows,VerticalScrollBarVisibility=ScrollBarVisibility.Auto});
            Content=panel;
            save.Click+=delegate {Configure();};
            undo.Click+=delegate {Configure();};
            days.SelectionChanged+=delegate {if(!loading) Configure();};
            Loaded+=delegate {List();};
            Closed+=delegate {if(session!=null) session.Cancel();};
        }
        void Configure() {
            if(days.SelectedItem==null) return;
            search.Clear();
            term="";
            Request(new {action="configure",expected=previous,enabled=save.IsChecked==true,days=(int)days.SelectedItem,
                remember_undo=save.IsChecked==true && undo.IsChecked==true});
        }
        void Delete(string id) {
            if(MessageBox.Show(this,id==null?"Clear all task history?":"Delete this task?",Title,
                MessageBoxButton.YesNo,MessageBoxImage.Warning,MessageBoxResult.No)!=MessageBoxResult.Yes) return;
            search.Clear();
            term="";
            if(id==null) Request(new {action="clear"});
            else Request(new {action="delete",id});
        }
        void List() {
            term=search.Text;
            Request(new {action="list",search=term});
        }
        void Request(object query,bool append=false) {
            if(session!=null) return;
            status.Text="Loading…";
            ((DockPanel)Content).IsEnabled=false;
            Map result=null;
            session=Bridge.Run(new {op="tasks",query},e=>{
                if(Bridge.Text(e,"event")=="result") result=e;
            },error=>{
                session=null;
                if(!IsVisible) return;
                loading=true;
                try {
                    if(error!=null || result==null) throw new InvalidOperationException();
                    Display(new JavaScriptSerializer().Deserialize<Map>(Bridge.Text(result,"text")),append);
                } catch(Exception) {
                    status.Text="Task history is unavailable. Refresh to try again.";
                    save.IsEnabled=days.IsEnabled=undo.IsEnabled=false;
                } finally { loading=false; ((DockPanel)Content).IsEnabled=true; }
            },true);
        }
        void Display(Map page,bool append) {
            var settings=(Map)page["settings"];
            previous=settings;
            save.IsEnabled=days.IsEnabled=undo.IsEnabled=true;
            save.IsChecked=(bool)settings["enabled"];
            days.SelectedItem=(int)settings["days"];
            undo.IsChecked=(bool)settings["remember_undo"];
            undo.Visibility=save.IsChecked==true?Visibility.Visible:Visibility.Collapsed;
            status.Text="";
            if(!append) rows.Children.Clear();
            else rows.Children.RemoveAt(rows.Children.Count-1);
            if(page.ContainsKey("tasks")) {
                foreach(Map item in (System.Collections.IEnumerable)page["tasks"]) {
                    string id=(string)item["id"];
                    string label=Bridge.Text(item,"kind")+"   "+Bridge.Text(item,"status")+"   "+Bridge.Text(item,"goal");
                    rows.Children.Add(Kit.Btn(label,()=>Request(new {action="detail",id,offset=0})));
                }
                if(rows.Children.Count==0) rows.Children.Add(Kit.Label("No matching tasks",13));
                if(page.ContainsKey("before")) rows.Children.Add(Kit.Btn("More",()=>
                    Request(new {action="list",search=term,before=page["before"]},true)));
            } else {
                string id=Bridge.Text(page["task"],"id");
                if(!append) {
                    rows.Children.Add(Kit.Row(Kit.Btn("All tasks",List),Kit.Btn("Delete…",()=>Delete(id))));
                    rows.Children.Add(Kit.Label(Bridge.Text(page["task"],"goal"),14,true));
                }
                foreach(Map entry in (System.Collections.IEnumerable)page["timeline"])
                    rows.Children.Add(Kit.Label(Bridge.Text(entry,"kind")+"    "+Bridge.Text(entry,"text"),13));
                if(page.ContainsKey("offset")) rows.Children.Add(Kit.Btn("More",()=>
                    Request(new {action="detail",id,offset=page["offset"]},true)));
            }
        }
    }
}
