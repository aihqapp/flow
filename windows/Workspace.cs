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
    public sealed class Workspace : Window {
        [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr hwnd, int id, uint modifiers, uint key);
        [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr hwnd, int id);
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
        readonly Button askTab, computerTab;
        Workspace() {
            Width=1060; Height=800; MinWidth=760; MinHeight=570;
            MaxHeight=SystemParameters.WorkArea.Height;
            WindowStartupLocation=WindowStartupLocation.CenterScreen;
            FontFamily=new FontFamily("Segoe UI"); FontSize=14;
            Background=Kit.Color("#FAFAFA"); Foreground=Kit.Color("#202728");
            var root = new DockPanel { Margin=new Thickness(20,12,20,16) };
            askTab=Kit.Btn("Ask",()=>Open("ask"));
            computerTab=Kit.Btn("Computer Use",()=>Open("computer"));
            var nav=Kit.Row(Kit.Label("Flow   ",22,true),askTab,computerTab);
            nav.Margin = new Thickness(0,0,0,12);
            DockPanel.SetDock(nav,Dock.Top);
            root.Children.Add(nav);
            root.Children.Add(view);
            Content=root;
            // Keep the hook on the main HWND even while the floating editor owns the panel.
            SourceInitialized += delegate {
                handle = new WindowInteropHelper(this).Handle;
                HwndSource.FromHwnd(handle).AddHook(OnMessage);
            };
            Closing += delegate { ArmStop(false); };
            StateChanged += delegate { computer.VisibilityChanged(); };
            SystemEvents.SessionSwitch += OnSessionSwitch;
            Closed += delegate {
                SystemEvents.SessionSwitch -= OnSessionSwitch;
                ask.Stop(); computer.Stop(); Voice.Stop();
            };
        }
        void OnSessionSwitch(object sender, SessionSwitchEventArgs e) {
            bool resume = e.Reason==SessionSwitchReason.SessionUnlock ||
                e.Reason==SessionSwitchReason.ConsoleConnect || e.Reason==SessionSwitchReason.RemoteConnect;
            computer.SessionChanged(!resume);
            if (!resume) Dispatcher.BeginInvoke(new Action(ask.Stop));
        }
        void Open(string mode) {
            bool chat = mode=="ask";
            if (!chat && computer.IsFloating) { computer.Float(); return; }
            Title=chat?"Flow Ask":"Flow Computer Use";
            if (view.Content != null && (view.Content == ask) != chat) {
                if (chat) computer.Stop(); else ask.Stop();
            }
            view.Content=chat?(object)ask:computer;
            askTab.FontWeight=chat?FontWeights.Bold:FontWeights.Normal;
            computerTab.FontWeight=chat?FontWeights.Normal:FontWeights.Bold;
            askTab.Background=chat?Kit.Color("#D7EEE8"):Brushes.White;
            computerTab.Background=chat?Brushes.White:Kit.Color("#D7EEE8");
            if (WindowState==WindowState.Minimized) WindowState=WindowState.Normal;
            Show(); Activate();
            ArmStop(!chat);
            if(mode=="float") computer.Float();
        }
        [STAThread]
        public static int Main(string[] args) {
            string[] modes={"ask","computer","float"};
            int index=args.Length==1 ? Array.IndexOf(modes,args[0]) : -1;
            if(index<0) return 2;
            string identity=WindowsIdentity.GetCurrent().User.Value+"|"+AppDomain.CurrentDomain.BaseDirectory+"|"+Environment.GetEnvironmentVariable("FLOW_DATA_DIR");
            string name=@"Local\FlowWorkspace-"+BitConverter.ToString(SHA256.Create().ComputeHash(Encoding.UTF8.GetBytes(identity)));
            var signals=Array.ConvertAll(modes,m=>new EventWaitHandle(false,EventResetMode.AutoReset,name+m));
            bool first;
            using(var mutex=new Mutex(false,name,out first)) {
                if (!first) { signals[index].Set(); return 0; }
                var app=new Application { ShutdownMode=ShutdownMode.OnMainWindowClose };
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
