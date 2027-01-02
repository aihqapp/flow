using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Interop;

namespace Flow {
    // Only the settings window of the authenticated, same-installation voice
    // process may occupy this slot. Never host a title match from another app.
    internal sealed class VoiceSurface : HwndHost {
        const string ThemeProperty="Flow.Workspace.Theme";
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern bool SetProp(IntPtr h,string name,IntPtr value);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr RemoveProp(IntPtr h,string name);
        const int WindowStyleIndex=-16, Child=0x40000000, Visible=0x10000000;
        const uint Frame=0x20, NoActivate=0x10, NoZ=4;
        IntPtr slot, panel;
        int pid, original;
        delegate bool Visitor(IntPtr h,IntPtr unused);
        [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visitor,IntPtr data);
        [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h,out int id);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder text,int size);
        [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
        [DllImport("user32.dll")] static extern IntPtr SetParent(IntPtr h,IntPtr parent);
        [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h,int field);
        [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr h,int field,int value);
        [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
        [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h,int mode);
        [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,int message,IntPtr w,IntPtr l);
        [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
        [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(int ex,string cls,string title,int style,int x,int y,int w,int h,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
        [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Bounds bounds);
        [StructLayout(LayoutKind.Sequential)] struct Bounds { public int Left,Top,Right,Bottom; }

        static bool Owned(IntPtr h,int id) {
            int owner;
            return h!=IntPtr.Zero && GetWindowThreadProcessId(h,out owner)!=0 && id==owner;
        }
        static string Call(string path,string args) {
            var info=new ProcessStartInfo(path,args) {UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true};
            using(var p=Process.Start(info)) {
                var result=p.StandardOutput.ReadToEndAsync();
                p.BeginErrorReadLine();
                if(!p.WaitForExit(12000)) {p.Kill();throw new TimeoutException();}
                if(p.ExitCode!=0 || !result.Wait(2000)) throw new InvalidOperationException();
                return result.Result;
            }
        }
        internal static int ShowPane(string pane) {
            var path=Bridge.Sibling("FlowVoice.exe");
            var report=new JavaScriptSerializer().DeserializeObject(Call(path,"status --json")) as System.Collections.Generic.Dictionary<string,object>;
            int id=Convert.ToInt32(report["pid"]);
            using(var host=Process.GetProcessById(id)) {
                if(!String.Equals(host.MainModule.FileName,path,StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException();
                Call(path,"window show "+pane+" --json");
                if(host.HasExited) throw new InvalidOperationException();
                return id;
            }
        }
        internal static IntPtr FindPanel(int id) {
            var timer=Stopwatch.StartNew();
            do {
                IntPtr match=IntPtr.Zero;
                EnumWindows(delegate(IntPtr h,IntPtr _) {
                    if(!Owned(h,id) || GetParent(h)!=IntPtr.Zero) return true;
                    var title=new StringBuilder(128);
                    GetWindowText(h,title,title.Capacity);
                    if(title.ToString()!="Flow Voice") return true;
                    match=h;return false;
                },IntPtr.Zero);
                if(match!=IntPtr.Zero) return match;
                Thread.Sleep(35);
            } while(timer.ElapsedMilliseconds<4500);
            throw new TimeoutException();
        }
        protected override HandleRef BuildWindowCore(HandleRef parent) {
            slot=CreateWindowEx(0,"STATIC","Flow voice settings",Child|Visible|0x02000000,0,0,1,1,parent.Handle,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
            return new HandleRef(this,slot);
        }
        protected override void DestroyWindowCore(HandleRef h) {
            Release();
            DestroyWindow(h.Handle);
            slot=IntPtr.Zero;
        }
        protected override void OnWindowPositionChanged(Rect r) {
            base.OnWindowPositionChanged(r);
            Fit();
        }
        internal bool Connected { get { return Attached(pid); } }
        internal bool Attached(int id) {
            return pid==id && Owned(panel,id) && (GetWindowLong(panel,WindowStyleIndex)&Child)!=0 && GetParent(panel)==slot && slot!=IntPtr.Zero;
        }
        internal void Attach(IntPtr h,int id) {
            if(slot==IntPtr.Zero || !Owned(h,id) || GetParent(h)!=IntPtr.Zero) throw new InvalidOperationException();
            using(var host=Process.GetProcessById(id))
                if(!String.Equals(host.MainModule.FileName,Bridge.Sibling("FlowVoice.exe"),StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException();
            if(!SetProp(h,ThemeProperty,(IntPtr)(Kit.Dark?2:1))) throw new InvalidOperationException();
            pid=id;panel=h;
            original=GetWindowLong(h,WindowStyleIndex);
            // Drop the caption, frame, system menu and popup bits while hosted.
            SetWindowLong(h,WindowStyleIndex,(original & ~unchecked((int)0x80cf0000))|Child);
            SetParent(h,slot);
            if(!Attached(id) || (GetWindowLong(h,WindowStyleIndex)&unchecked((int)0x80cf0000))!=0) {Release();throw new InvalidOperationException();}
            Fit();
            ShowWindow(h,5);
        }
        void Fit() {
            Bounds r;
            if(Attached(pid) && GetClientRect(slot,out r))
                SetWindowPos(panel,IntPtr.Zero,0,0,r.Right,r.Bottom,Frame|NoActivate|NoZ);
        }
        internal void Release() {
            if(Owned(panel,pid) && (GetParent(panel)==slot || GetParent(panel)==IntPtr.Zero)) {
                RemoveProp(panel,ThemeProperty);
                ShowWindow(panel,0);
                SetParent(panel,IntPtr.Zero);
                if(GetParent(panel)!=IntPtr.Zero) {
                    // Never restore a top-level style while still parented.
                    PostMessage(panel,0x10,IntPtr.Zero,IntPtr.Zero);
                    return;
                }
                SetWindowLong(panel,WindowStyleIndex,original & ~Visible);
                // Let the tray host release its GPU surface and resume its
                // normal keyboard listener, just like closing native settings.
                PostMessage(panel,0x10,IntPtr.Zero,IntPtr.Zero);
            }
            panel=IntPtr.Zero;pid=0;
        }
    }
}
