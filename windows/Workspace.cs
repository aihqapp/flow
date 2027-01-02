using System;
using System.Text;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Threading;
using Microsoft.Win32;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Interop;
using System.Runtime.InteropServices;

namespace Flow {
    public sealed partial class Workspace : Window {
        [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr hwnd, int id, uint modifiers, uint key);
        [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr hwnd, int id);
        [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr hwnd,int attribute,ref int value,int size);
        const int StopId = 0x464c, HotKeyMessage = 0x0312;
        const uint CtrlShiftNoRepeat = 0x4006, F11 = 0x7a;
        IntPtr handle;
        bool registered;
        IntPtr OnMessage(IntPtr hwnd, int message, IntPtr id, IntPtr data, ref bool handled) {
            if (registered && message == HotKeyMessage && id == (IntPtr)StopId && view.Content == computer) {
                handled = true;
                computer.EmergencyStop();
            }
            return IntPtr.Zero;
        }
        void ArmStop(bool enable) {
            if (enable && !registered)
                registered = RegisterHotKey(handle, StopId, CtrlShiftNoRepeat, F11);
            if (!enable && registered && UnregisterHotKey(handle, StopId))
                registered = false;
            computer.ShowShortcut(registered);
        }
        readonly AskPane ask = new AskPane();
        readonly ComputerPane computer = new ComputerPane();
        readonly ContentControl view = new ContentControl { HorizontalContentAlignment=HorizontalAlignment.Stretch,VerticalContentAlignment=VerticalAlignment.Stretch };
        readonly GooglePane google = new GooglePane();
        readonly ScrollViewer syncView = new ScrollViewer { VerticalScrollBarVisibility=ScrollBarVisibility.Auto };
        readonly HomePane home;
        Workspace() {
            syncView.Content=google;
            home=new HomePane(google,Appearance,()=>Open("google"));
            home.SetupRequested=()=>ShowSetup(false);
            home.ViewHistory=()=>ShowVoicePane("history");
            transforms.ViewHistory=()=>Open("home");
            home.TransformPreview=text=>{
                if(transforms.HasDraft && MessageBox.Show(this,"Replace your current transform draft with this preview?",
                    "Open in Transforms",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)!=MessageBoxResult.Yes) return;
                if(switching) return;
                Open("transforms");
                transforms.OpenDraft(text);
            };
            scratch.OpenTransforms=home.TransformPreview;
            transforms.OpenProvider=ask.ProviderPicker;
            Width=Math.Min(996,SystemParameters.WorkArea.Width);
            Height=Math.Min(799,SystemParameters.WorkArea.Height);
            MinWidth=Math.Min(820,Width); MinHeight=Math.Min(620,Height);
            WindowStartupLocation=WindowStartupLocation.CenterScreen;
            FontFamily=new FontFamily("Segoe UI"); FontSize=13;
            Background=Kit.Rail; Foreground=Kit.Ink;
            UseLayoutRounding=true;
            var root=new DockPanel();
            var sidebar=Sidebar();
            DockPanel.SetDock(sidebar,Dock.Left);
            root.Children.Add(sidebar);
            root.Children.Add(new Border {Child=view,CornerRadius=new CornerRadius(10),Background=Kit.Paper,
                BorderThickness=new Thickness(0),Margin=new Thickness(0,7,7,7),Padding=new Thickness(0)});
            Content=root;
            Loaded+=delegate {google.Resume();};
            // Keep the hook on the main HWND even while the floating editor owns the panel.
            SourceInitialized += delegate {
                handle = new WindowInteropHelper(this).Handle;
                if (Kit.Dark) {
                    int dark = 1;
                    DwmSetWindowAttribute(handle,20,ref dark,sizeof(int));
                }
                HwndSource.FromHwnd(handle).AddHook(OnMessage);
            };
            Closing += delegate(object sender,System.ComponentModel.CancelEventArgs e) {
                if(switching) { closeAfterSwitch=true; e.Cancel=true; return; }
                if(!scratch.ConfirmClose(this)) { e.Cancel=true; return; }
                ++navigation;
                voiceSurface.Release();
                ArmStop(false);
            };
            StateChanged += delegate { computer.VisibilityChanged(); };
            SystemEvents.SessionSwitch += OnSessionSwitch;
            Closed += delegate {
                SystemEvents.SessionSwitch -= OnSessionSwitch;
                ask.Stop(); computer.Stop(); google.CloseWorkspace(); Voice.Stop();
            };
        }
        void OnSessionSwitch(object sender, SessionSwitchEventArgs e) {
            bool resume = e.Reason==SessionSwitchReason.SessionUnlock ||
                e.Reason==SessionSwitchReason.ConsoleConnect || e.Reason==SessionSwitchReason.RemoteConnect;
            computer.SessionChanged(!resume);
            if (!resume) Dispatcher.BeginInvoke(new Action(ask.Stop));
        }
        void ShowSetup(bool permissionsOnly) {
            Setup.Show(this,route=>{
                if(route=="permissions") ShowSetup(true);
                else if(Array.IndexOf(nativePanes,route)>=0) ShowVoicePane(route);
                else if(route=="ask" || route=="computer") Open(route);
            },permissionsOnly);
        }
        void Open(string mode) {
            if(switching) return;
            if(mode=="provider" || mode=="reply-voice") {
                if(!IsVisible) Open("home");
                if(WindowState==WindowState.Minimized) WindowState=WindowState.Normal;
                Activate();
                Dispatcher.BeginInvoke(new Action(delegate {
                    if(mode=="provider") ask.ProviderPicker(); else ask.ReplyVoicePicker();
                }));
                return;
            }
            bool chat = mode=="ask", settings=mode=="google", control=mode=="computer"||mode=="float";
            if (control && computer.IsFloating) { computer.Float(); return; }
            Title=chat?"Flow Ask":settings?"Flow Google sync":control?"Flow Computer Use":"Flow Home";
            if(view.Content==computer && !control) computer.Stop();
            if(view.Content==ask && !chat) ask.Stop();
            ++navigation;
            voiceSurface.Release();
            if(mode=="writing") { view.Content=writing; Title="Flow Writing styles"; }
            else if(mode=="scratch") { view.Content=scratch; Title="Flow Scratchpad"; }
            else if(mode=="transforms") { view.Content=transforms; Title="Flow Transforms"; }
            else view.Content=chat?(object)ask:settings?(object)syncView:control?(object)computer:home;
            search.Clear();
            SelectRoute(control?"computer":mode);
            if (WindowState==WindowState.Minimized) WindowState=WindowState.Normal;
            Show(); Activate();
            ArmStop(control);
            if(mode=="float") computer.Float();
        }
        [STAThread]
        public static int Main(string[] args) {
            if (args.Length == 1 && args[0] == "practice") return ComputerPractice.Run();
            string[] modes={"ask","computer","float","google","home","scratch","writing","transforms","provider","reply-voice"};
            int index=args.Length==1 ? Array.IndexOf(modes,args[0]) : -1;
            if(index<0) return 2;
            string data=Environment.GetEnvironmentVariable("FLOW_DATA_DIR");
            string engine=Environment.GetEnvironmentVariable("FLOW_ENGINE_DIR");
            if(!String.IsNullOrEmpty(engine) && String.IsNullOrWhiteSpace(data)) return 2;
            string identity=String.Join("|",WindowsIdentity.GetCurrent().User.Value,
                AppDomain.CurrentDomain.BaseDirectory,data,engine);
            string name=@"Local\FlowWorkspace-"+BitConverter.ToString(SHA256.Create().ComputeHash(Encoding.UTF8.GetBytes(identity)));
            var signals=Array.ConvertAll(modes,m=>new EventWaitHandle(false,EventResetMode.AutoReset,name+m));
            bool first;
            using(var mutex=new Mutex(false,name,out first)) {
                if (!first) { signals[index].Set(); return 0; }
                var app=new Application { ShutdownMode=ShutdownMode.OnMainWindowClose };
                Kit.Install(app);
                var window=new Workspace();
                app.MainWindow=window;
                var timer=new System.Windows.Threading.DispatcherTimer { Interval=TimeSpan.FromMilliseconds(250) };
                timer.Tick+=delegate {
                    int next=WaitHandle.WaitAny(signals,0);
                    if(next!=WaitHandle.WaitTimeout) window.Open(modes[next]);
                };
                timer.Start();
                window.Open(args[0]);
                return app.Run();
            }
        }
    }
}
