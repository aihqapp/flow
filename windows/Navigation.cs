using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace Flow {
    public sealed partial class Workspace {
        readonly Dictionary<string,Button> destinations=new Dictionary<string,Button>();
        readonly Dictionary<string,Action> routes=new Dictionary<string,Action>();
        readonly TextBox search=Kit.Field("Search settings");
        readonly StackPanel mainList=new StackPanel(), footer=new StackPanel();
        readonly TextBlock noResults=Kit.Label("No matching screens",12);
        readonly ScratchpadPane scratch=new ScratchpadPane();
        readonly WritingPane writing=new WritingPane();
        readonly TransformsPane transforms=new TransformsPane();
        bool compact=Kit.Load("CompactSidebar")=="on";
        Button compactButton;
        int navigation;
        bool switching,closeAfterSwitch;
        readonly VoiceSurface voiceSurface=new VoiceSurface();
        static readonly string[] nativePanes={"settings","models","history","meetings","output","labs","whats-new","modes","shortcuts","annotate"};

        // The bundled client talks to the existing owner-only host pipe. Never
        // fall back to a global executable or accept a free-form argument.
        internal static async void ShowVoicePane(string pane) {
            var window=Application.Current.MainWindow as Workspace;
            if (window==null || window.switching || !nativePanes.Contains(pane)) return;
            if (!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR")) &&
                String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR"))) {
                Kit.ShowError("Voice settings need a matching test voice host."); return;
            }
            if (window.computer.IsFloating) { window.computer.Float(); return; }
            window.switching=true;
            int turn=++window.navigation;
            if(window.view.Content==window.ask) window.ask.Stop();
            if(window.view.Content==window.computer) window.computer.Stop();
            try {
                int id=await Task.Run(()=>VoiceSurface.ShowPane(pane));
                if(turn!=window.navigation || !window.IsVisible) return;
                var surface=window.voiceSurface;
                if(!surface.Attached(id)) {
                    var hwnd=await Task.Run(()=>VoiceSurface.FindPanel(id));
                    if(turn!=window.navigation || !window.IsVisible) return;
                    window.view.Content=surface;
                    window.UpdateLayout();
                    surface.Attach(hwnd,id);
                }
                window.ArmStop(false);
                window.search.Clear();
                window.SelectRoute(pane);
                window.Title="Flow "+(pane=="settings"?"General":pane=="whats-new"?"What's new":Char.ToUpperInvariant(pane[0])+pane.Substring(1));
                window.Activate();
            } catch(Exception) {
                if(!window.IsVisible) return;
                if(window.view.Content==window.voiceSurface && !window.voiceSurface.Connected) {
                    window.voiceSurface.Release();
                    window.view.Content=window.home;
                    window.SelectRoute("home");
                    window.Title="Flow Home";
                }
                Kit.ShowError("This screen is unavailable. Check that Flow Voice is running and the feature is allowed.");
            } finally {
                window.switching=false;
                if(window.closeAfterSwitch) { window.closeAfterSwitch=false; window.Close(); }
            }
        }
        void AddRoute(string id,string label,string symbol,Action route) {
            var glyph=Kit.Label(symbol,16);
            glyph.FontFamily=new FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets");
            glyph.Margin=new Thickness(0,0,9,0);
            glyph.Width=19;
            glyph.Foreground=Kit.Muted;
            var name=Kit.Label(label,13);
            name.Margin=new Thickness(0);
            var button=Kit.Btn(label,route);
            button.Content=Kit.Row(glyph,name);
            AutomationProperties.SetName(button,label);
            button.HorizontalContentAlignment=HorizontalAlignment.Left;
            button.Padding=new Thickness(10,6,6,6);
            button.Margin=new Thickness(0,1,0,1);
            button.MinHeight=34;
            button.Background=button.BorderBrush=Brushes.Transparent;
            button.Tag=id;
            routes.Add(id,route);
            destinations.Add(id,button);
            mainList.Children.Add(button);
        }
        void SelectRoute(string mode) {
            foreach(var item in destinations) {
                bool selected=mode==item.Key;
                var b=item.Value;
                b.Background=selected?Kit.RowSelection:Brushes.Transparent;
                b.FontWeight=selected?FontWeights.SemiBold:FontWeights.Normal;
                ((TextBlock)((StackPanel)b.Content).Children[0]).Foreground=selected?Kit.Highlight:Kit.Muted;
                AutomationProperties.SetItemStatus(b,selected?"Selected":"");
            }
        }
        readonly System.Windows.Controls.Primitives.UniformGrid quick =
            new System.Windows.Controls.Primitives.UniformGrid { Rows=1,Columns=2 };
        bool shortcutsAvailable, readingRoutes;
        async void RefreshRoutes() {
            if(readingRoutes || String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR")) !=
                String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR"))) return;
            readingRoutes=true;
            try {
                shortcutsAvailable=await Task.Run(()=>{
                    var flags=new HashSet<string>();
                    foreach(System.Collections.Generic.Dictionary<string,object> row in (object[])GoogleSync.Settings()["settings"])
                        if(Object.Equals(Bridge.Get(row,"value"),true)) flags.Add(Bridge.Text(row,"key"));
                    return flags.Contains("labs.new_settings_window") && flags.Contains("labs.keyboard_shortcuts");
                });
                FilterRoutes();
            } catch(Exception) { shortcutsAvailable=false; FilterRoutes(); }
            finally { readingRoutes=false; }
        }
        void ArrangeSidebar() {
            quick.Children.Clear();
            footer.Children.Clear();
            footer.Orientation=Orientation.Horizontal;
            mainList.Children.Remove(quick);
            foreach(var key in new[]{"ask","computer","labs","whats-new"}) {
                var b=destinations[key];
                mainList.Children.Remove(b);
                ((StackPanel)b.Content).Children[1].Visibility=compact?Visibility.Collapsed:Visibility.Visible;
                b.HorizontalContentAlignment=compact?HorizontalAlignment.Center:HorizontalAlignment.Left;
                b.ToolTip=compact?AutomationProperties.GetName(b):null;
                if(key=="ask" || key=="computer") {
                    if(compact) quick.Children.Add(b);
                    else mainList.Children.Insert(mainList.Children.IndexOf(destinations["settings"]),b);
                } else if(compact) footer.Children.Add(b);
                else mainList.Children.Add(b);
            }
            if(compact) mainList.Children.Insert(mainList.Children.IndexOf(destinations["home"]),quick);
            compactButton.ToolTip=compact?"Use regular sidebar":"Use compact sidebar";
            AutomationProperties.SetName(compactButton,(string)compactButton.ToolTip);
            FilterRoutes();
        }
        void FilterRoutes() {
            string text=search.Text.Trim();
            foreach(var b in destinations.Values) {
                string key=(string)b.Tag;
                string terms=AutomationProperties.GetName(b);
                if(key=="settings") terms+=" settings microphone input device hotkey provider reply voice";
                if(key=="google") terms+=" account backup";
                if(key=="labs") terms+=" experiments recovery";
                bool show=(key!="shortcuts" || shortcutsAvailable) &&
                    terms.IndexOf(text,StringComparison.CurrentCultureIgnoreCase)>=0;
                b.Visibility=show?Visibility.Visible:Visibility.Collapsed;
            }
            quick.Visibility=compact && quick.Children.Cast<Button>().Any(b=>b.Visibility==Visibility.Visible)
                ?Visibility.Visible:Visibility.Collapsed;
            noResults.Visibility=destinations.Values.Any(b=>b.Visibility==Visibility.Visible)?Visibility.Collapsed:Visibility.Visible;
        }
        FrameworkElement Sidebar() {
            var rail=new DockPanel {Width=184,Margin=new Thickness(8,39,8,12)};
            var shell=new Border{Background=Kit.Rail,Child=rail};
            search.Margin=new Thickness(0,0,0,9);
            search.FontSize=13;
            search.MaxLength=64;
            search.MinHeight=33;
            search.Padding=new Thickness(9,6,9,6);
            search.ToolTip="Search screens (Ctrl + K)";
            search.TextChanged+=delegate {FilterRoutes();};
            search.KeyDown+=delegate(object sender,KeyEventArgs e) {
                if(e.Key==Key.Escape) { search.Clear(); e.Handled=true; }
                if(e.Key!=Key.Enter) return;
                var visible=destinations.Values.Where(b=>b.Visibility==Visibility.Visible).ToArray();
                if(visible.Length==1) {search.Clear(); routes[(string)visible[0].Tag]();}
                e.Handled=true;
            };
            PreviewKeyDown+=delegate(object sender,KeyEventArgs e) {
                if(e.Key==Key.K && Keyboard.Modifiers==ModifierKeys.Control) {
                    search.Focus();search.SelectAll();e.Handled=true;
                }
            };
            var box=new Grid();
            box.Children.Add(search);
            var hint=Kit.Label("Ctrl K",11);
            hint.Foreground=Kit.Muted;
            hint.HorizontalAlignment=HorizontalAlignment.Right;
            hint.Margin=new Thickness(0,9,10,10);
            hint.IsHitTestVisible=false;
            box.Children.Add(hint);
            Action updateHint=()=>hint.Visibility=search.Text.Length==0 && !search.IsKeyboardFocused
                ?Visibility.Visible:Visibility.Collapsed;
            search.TextChanged+=delegate {updateHint();};
            search.IsKeyboardFocusedChanged+=delegate {updateHint();};
            DockPanel.SetDock(box,Dock.Top);
            rail.Children.Add(box);
            AddRoute("home","Home","\uE80F",()=>Open("home"));
            AddRoute("ask","Ask","\uE945",()=>Open("ask"));
            AddRoute("computer","Computer Use","\uE962",()=>Open("computer"));
            AddRoute("settings","General","\uE713",()=>ShowVoicePane("settings"));
            AddRoute("shortcuts","Shortcuts","\uE765",()=>ShowVoicePane("shortcuts"));
            Activated+=delegate {RefreshRoutes();};
            AddRoute("output","Output","\uE8D2",()=>ShowVoicePane("output"));
            AddRoute("writing","Writing styles","\uE8D3",()=>Open("writing"));
            AddRoute("transforms","Transforms","\uE771",()=>Open("transforms"));
            AddRoute("scratch","Scratchpad","\uE70B",()=>Open("scratch"));
            AddRoute("history","History","\uE81C",()=>ShowVoicePane("history"));
            AddRoute("meetings","Meetings","\uE716",()=>ShowVoicePane("meetings"));
            AddRoute("annotate","Annotate","\uE70F",()=>ShowVoicePane("annotate"));
            AddRoute("google","Google sync","\uE895",()=>Open("google"));
            AddRoute("labs","Labs","\uE9D9",()=>ShowVoicePane("labs"));
            AddRoute("whats-new","What's new","\uE8F1",()=>ShowVoicePane("whats-new"));
            var accountRow=(StackPanel)destinations["google"].Content;
            var photo=new Image {Width=19,Height=19,Margin=new Thickness(0,0,9,0),
                Clip=new EllipseGeometry(new Point(9.5,9.5),9.5,9.5),Visibility=Visibility.Collapsed};
            accountRow.Children.Insert(1,photo);
            google.AvatarChanged+=image=>{
                photo.Source=image;
                photo.Visibility=image==null?Visibility.Collapsed:Visibility.Visible;
                accountRow.Children[0].Visibility=image==null?Visibility.Visible:Visibility.Collapsed;
            };
            var lower=new StackPanel();
            lower.Children.Add(footer);
            var tools=new DockPanel {Margin=new Thickness(0,8,0,0)};
            compactButton=Kit.Btn("\uE700",delegate {compact=!compact;Kit.Save("CompactSidebar",compact?"on":"off");ArrangeSidebar();});
            compactButton.FontFamily=new FontFamily("Segoe MDL2 Assets");
            compactButton.Padding=new Thickness(7,3,7,3);
            var theme=Kit.Btn("\uE793",Appearance);
            theme.FontFamily=compactButton.FontFamily;
            theme.Padding=compactButton.Padding;
            theme.ToolTip="Workspace appearance";
            AutomationProperties.SetName(theme,"Workspace appearance");
            foreach(var b in new[]{compactButton,theme}) {
                b.Background=b.BorderBrush=Brushes.Transparent;
                DockPanel.SetDock(b,Dock.Right);
                tools.Children.Add(b);
            }
            var product=Kit.Label("Flow Voice",12,true);
            var version=String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR")) ? Microsoft.Win32.Registry.GetValue(@"HKEY_CURRENT_USER\Software\aihqapp\Flow Voice\Installer","Version",null) as string : null;
            if(String.IsNullOrEmpty(Environment.GetEnvironmentVariable("FLOW_DATA_DIR")) && !String.IsNullOrEmpty(version))
                product.Text+=" v"+version;
            product.Foreground=Kit.Muted;
            tools.Children.Add(product);
            lower.Children.Add(tools);
            DockPanel.SetDock(lower,Dock.Bottom);
            rail.Children.Add(lower);
            mainList.Children.Insert(0,noResults);
            noResults.Visibility=Visibility.Collapsed;
            rail.Children.Add(new ScrollViewer{Content=mainList,VerticalScrollBarVisibility=ScrollBarVisibility.Auto});
            ArrangeSidebar();
            return shell;
        }
        void Appearance() {
            var menu=new ContextMenu();
            foreach(string option in new[]{"System","Light","Dark"}) {
                var item=new MenuItem{Header=option,IsChecked=(Kit.Load("WorkspaceAppearance")==""?"system":Kit.Load("WorkspaceAppearance"))==option.ToLowerInvariant()};
                item.Click+=delegate {
                    Kit.Save("WorkspaceAppearance",option.ToLowerInvariant());
                    MessageBox.Show(this,"The workspace appearance will change the next time you open it.","Flow Voice");
                };
                menu.Items.Add(item);
            }
            menu.IsOpen=true;
        }
    }
}
