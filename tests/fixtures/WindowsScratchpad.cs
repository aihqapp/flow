using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using Microsoft.Win32;

public static class ScratchFixture {
    static readonly IntPtr CurrentUser = new IntPtr(unchecked((int)0x80000001));
    [DllImport("advapi32.dll", CharSet=CharSet.Unicode)]
    static extern int RegCreateKeyEx(IntPtr root, string subkey, int reserved, string cls, int options, int access, IntPtr security, out IntPtr key, out int disposition);
    [DllImport("advapi32.dll")] static extern int RegOverridePredefKey(IntPtr root, IntPtr key);
    [DllImport("advapi32.dll")] static extern int RegCloseKey(IntPtr key);
    static readonly BindingFlags Flags = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    const string Store = @"HKEY_CURRENT_USER\Software\aihqapp\Flow Workspace";
    const string Preference = "ScratchpadDrafts";
    static object Call(object target, string method, params object[] args) {
        return target.GetType().GetMethod(method,Flags).Invoke(target,args);
    }
    static void Check(bool check, string message) { if (!check) throw new Exception(message); }
    static TabControl Tabs(object pane) { return (TabControl)pane.GetType().GetField("tabs",Flags).GetValue(pane); }
    static TextBox Editor(object pane) { return (TextBox)Call(pane,"Editor"); }
    static byte[] Encrypted() { return (byte[])Registry.GetValue(Store,Preference,null); }
    [STAThread]
    public static int Main(string[] args) {
        string root = @"Software\Flow Scratchpad Fixture " + Guid.NewGuid();
        IntPtr isolated;
        int disposition;
        Check(RegCreateKeyEx(CurrentUser, root, 0, null, 1, 0xF003F, IntPtr.Zero, out isolated, out disposition) == 0 && disposition == 1,
            "Unable to create a new volatile fixture hive");
        try {
            IntPtr scratch;
            Check(RegCreateKeyEx(isolated, @"Software\aihqapp\Flow Workspace", 0, null, 1, 0xF003F, IntPtr.Zero,
                out scratch, out disposition)==0,"Cannot initialize isolated preferences");
            RegCloseKey(scratch);
            Check(RegOverridePredefKey(CurrentUser,isolated)==0,"Unable to isolate current user registry");
            Environment.SetEnvironmentVariable("FLOW_DATA_DIR",null);
            Environment.SetEnvironmentVariable("FLOW_ENGINE_DIR",null);
            var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            var assembly = Assembly.LoadFrom(args[0]);
            var type = assembly.GetType("Flow.ScratchpadPane",true);
            Func<object> create = () => Activator.CreateInstance(type,true);
            var pane = create();
            Editor(pane).Text = "First sample: caf\u00e9\r\nSecond line";
            Call(pane,"AddDraft",false,null);
            Editor(pane).Text = "Selected sample";
            var frame = new DispatcherFrame();
            var done = new DispatcherTimer { Interval=TimeSpan.FromMilliseconds(850) };
            done.Tick += delegate { done.Stop(); frame.Continue=false; };
            done.Start();
            Dispatcher.PushFrame(frame);
            var encrypted = Encrypted();
            Check(encrypted != null && !Encoding.UTF8.GetString(encrypted).Contains("Selected sample"),"Storage exposed plaintext");
            string json = Encoding.UTF8.GetString(ProtectedData.Unprotect(encrypted,null,DataProtectionScope.CurrentUser));
            Check(json.Contains("Selected sample"),"DPAPI did not round-trip fixture");
            var restored = create();
            Check(Tabs(restored).Items.Count == 2 && Tabs(restored).SelectedIndex == 1 &&
                Editor(restored).Text == "Selected sample","Selected draft did not restore");
            Tabs(restored).SelectedIndex = 0;
            Check(Editor(restored).Text == "First sample: caf\u00e9\r\nSecond line","Multiline Unicode draft did not restore");
            for (int i=0;i<8;i++) Call(restored,"AddDraft",false,null);
            Check(Tabs(restored).Items.Count == 5,"Five-draft limit failed");
            Check((bool)Call(restored,"ConfirmClose",new object[]{null}),"Close did not flush");
            var reopened = create();
            Check(Tabs(reopened).Items.Count == 5 && Tabs(reopened).SelectedIndex == 4,"Close flush did not persist");
            var stale = create();
            Call(reopened,"CloseDraft"); // Selected tab is empty.
            Check((bool)Call(reopened,"SaveDrafts") && Tabs(create()).Items.Count==4,"Closed empty draft reappeared");
            Tabs(stale).SelectedIndex=0;
            Editor(stale).Text="Concurrent unsaved edit";
            Check(!(bool)Call(stale,"SaveDrafts") && Tabs(create()).Items.Count==4 &&
                Editor(stale).Text=="Concurrent unsaved edit","Stale snapshot restored a deleted tab or lost edits");
            Environment.SetEnvironmentVariable("FLOW_DATA_DIR","fixture-profile");
            var fixture = create();
            Check(Tabs(fixture).Items.Count==1 && Editor(fixture).Text=="","Fixture loaded real data");
            Editor(fixture).Text="Isolated";
            Check((bool)Call(fixture,"SaveDrafts"),"Fixture save failed");
            Environment.SetEnvironmentVariable("FLOW_DATA_DIR",null);
            Check(Tabs(create()).Items.Count==4,"Fixture modified stored data");
            byte[] damaged = { 1, 2, 3, 4 };
            Registry.SetValue(Store,Preference,damaged);
            var failed = create();
            Editor(failed).Text="Keep this in memory";
            Check(!(bool)Call(failed,"SaveDrafts"),"Unreadable storage was overwritten");
            Check(Encrypted().Length==4 && Editor(failed).Text=="Keep this in memory","Recovery lost data");
            Console.WriteLine("PASS encrypted debounce, restore, five tabs, selection, close flush, fixture isolation, unreadable-store safety");
            app.Shutdown();
            return 0;
        } finally {
            RegOverridePredefKey(CurrentUser,IntPtr.Zero);
            RegCloseKey(isolated);
            Registry.CurrentUser.DeleteSubKeyTree(root,false);
        }
    }
}
