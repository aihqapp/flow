using System;
using System.Diagnostics;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Flow
{
    // A PID and HWND can both be reused. A data-free property disappears
    // with the original HWND. Remove it when the user ends the session.
    internal sealed class DesktopWindow : IDisposable
    {
        [DllImport("user32.dll")] internal static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
        delegate bool Visitor(IntPtr hwnd,IntPtr data);
        [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visit,IntPtr data);
        [DllImport("user32.dll")] static extern int GetWindowTextLengthW(IntPtr hwnd);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
        [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int size);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool SetProp(IntPtr hwnd, string key, IntPtr data);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr GetProp(IntPtr hwnd, string key);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr RemoveProp(IntPtr hwnd, string key);
        [DllImport("kernel32.dll")] static extern uint GetCurrentProcessId();
        [StructLayout(LayoutKind.Sequential)]
        struct InputInfo { public uint size, tick; }
        [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref InputInfo info);
        internal static uint? LastInput() {
            var info = new InputInfo { size = (uint)Marshal.SizeOf(typeof(InputInfo)) };
            return GetLastInputInfo(ref info) ? (uint?)info.tick : null;
        }
        internal readonly IntPtr Handle;
        internal static bool ComposerInFront() {
            uint pid;
            return GetWindowThreadProcessId(GetForegroundWindow(),out pid)!=0 && pid==GetCurrentProcessId();
        }
        [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent,Visitor visit,IntPtr data);
        [DllImport("kernel32.dll",CharSet=CharSet.Unicode,ExactSpelling=true)]
        static extern int GetPackageFamilyName(IntPtr process,ref int length,StringBuilder name);
        internal static bool InboxApp(IntPtr handle,bool notes,bool child=false) {
            uint id;
            if(GetWindowThreadProcessId(handle,out id)==0) return false;
            try {
                using(var app=Process.GetProcessById((int)id)) {
                    if(!notes && !child && app.ProcessName=="ApplicationFrameHost" &&
                        String.Equals(app.MainModule.FileName,System.IO.Path.Combine(Environment.SystemDirectory,"ApplicationFrameHost.exe"),StringComparison.OrdinalIgnoreCase)) {
                        bool found=false;
                        EnumChildWindows(handle,(h,p)=>{ found=InboxApp(h,false,true); return !found; },IntPtr.Zero);
                        return found;
                    }
                    if(!String.Equals(app.ProcessName,notes?"Notepad":"CalculatorApp",StringComparison.OrdinalIgnoreCase)) return false;
                    int size=128;
                    var family=new StringBuilder(size);
                    return GetPackageFamilyName(app.Handle,ref size,family)==0 &&
                        family.ToString()==(notes?"Microsoft.WindowsNotepad_8wekyb3d8bbwe":"Microsoft.WindowsCalculator_8wekyb3d8bbwe");
                }
            } catch(Exception) { return false; }
        }
        internal static IntPtr FindInbox(bool notes) {
            IntPtr result=IntPtr.Zero;
            if(!EnumWindows((h,p)=>{
                if(IsWindowVisible(h) && GetWindowTextLengthW(h)>0 && InboxApp(h,notes)) {
                    if(result!=IntPtr.Zero) return false;
                    result=h;
                }
                return true;
            },IntPtr.Zero)) throw new InvalidOperationException();
            return result;
        }
        // The System32 shim can fall back to classic Notepad during
        // package startup. Activate the exact app whose controls we verify.
        [ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        interface IApplicationActivationManager {
            void ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string appId,
                [MarshalAs(UnmanagedType.LPWStr)] string arguments, uint options, out uint process);
        }
        internal static uint LaunchNotepad() {
            var cls=Type.GetTypeFromCLSID(new Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C"),true);
            var manager=(IApplicationActivationManager)Activator.CreateInstance(cls);
            try {
                uint process;
                manager.ActivateApplication("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",null,0,out process);
                if(process==0) throw new InvalidOperationException();
                return process;
            } finally { Marshal.ReleaseComObject(manager); }
        }
        internal static Dictionary<IntPtr,uint> NotepadWindows() {
            var windows=new Dictionary<IntPtr,uint>();
            if(!EnumWindows((h,p)=>{
                uint id;
                if(IsWindowVisible(h) && InboxApp(h,true) && GetWindowThreadProcessId(h,out id)!=0)
                    windows[h]=id;
                return true;
            },IntPtr.Zero)) throw new InvalidOperationException();
            return windows;
        }
        internal static IntPtr ActivatedNotepad(Dictionary<IntPtr,uint> before,uint activation) {
            IntPtr root=GetAncestor(GetForegroundWindow(),2);
            var current=NotepadWindows();
            uint owner;
            if(!current.TryGetValue(root,out owner) || IsIconic(root)) return IntPtr.Zero;
            int added=0;
            foreach(var h in current.Keys) if(!before.ContainsKey(h)) added++;
            // Notepad may relay activation to an existing packaged process.
            // A relay must produce exactly one new foreground window in that process.
            if(before.ContainsKey(root))
                return added==0 && current.Count==1 && owner==activation && before[root]==owner ? root : IntPtr.Zero;
            if(added!=1) return IntPtr.Zero;
            if(owner==activation) return root;
            foreach(var prior in before) {
                uint live;
                if(prior.Value==owner && current.TryGetValue(prior.Key,out live) && live==owner) return root;
            }
            return IntPtr.Zero;
        }
        internal static string InboxIdentity(IntPtr h) {
            uint pid;
            if(GetWindowThreadProcessId(h,out pid)==0) return null;
            try { return NativeControls.Identify(h,(int)pid); }
            catch(InvalidOperationException) { return null; }
            catch(ArgumentException) { return null; }
        }
        internal static DesktopWindow BindInbox(IntPtr h,int index) {
            uint pid;
            GetWindowThreadProcessId(h,out pid);
            return new DesktopWindow(h,index,NativeControls.Identify(h,(int)pid));
        }
        // Only a direct floating request can name a new process. Reject
        // ambiguous apps before inspecting a target or changing foreground.
        internal static IntPtr ResolveNamed(string name,uint input,out string identity) {
            var processes=Process.GetProcessesByName(name);
            IntPtr candidate=IntPtr.Zero;
            int count=0;
            try {
                if(processes.Length!=1 || !String.Equals(processes[0].ProcessName,name,StringComparison.OrdinalIgnoreCase))
                    throw new InvalidOperationException();
                int id=processes[0].Id;
                if(!EnumWindows(delegate(IntPtr hwnd,IntPtr data) {
                    uint pid;
                    if(GetWindowThreadProcessId(hwnd,out pid)!=0 && pid==id && IsWindowVisible(hwnd) &&
                       GetWindowTextLengthW(hwnd)>0) { candidate=hwnd; count++; }
                    return true;
                },IntPtr.Zero) || count!=1 || IsIconic(candidate)) throw new InvalidOperationException();
                identity=NativeControls.Identify(candidate,id);
                uint owner;
                if(processes[0].HasExited || GetWindowThreadProcessId(candidate,out owner)==0 || owner!=id || input!=LastInput())
                    throw new InvalidOperationException();
                return candidate;
            } finally { foreach(var process in processes) process.Dispose(); }
        }
        internal readonly string AppName;
        readonly uint pid, thread;
        readonly string marker = "Flow.Selection." + Guid.NewGuid().ToString("N");
        readonly string title, label, identity;
        internal DesktopWindow(IntPtr handle, int index) : this(handle,index,null) {}
        // Explicitly named targets can be pinned before focus. They are
        // still observed only through OnWindow's foreground checks.
        internal DesktopWindow(IntPtr handle, int index, string namedIdentity)
        {
            Handle = handle;
            thread = GetWindowThreadProcessId(handle, out pid);
            if (thread == 0 || pid == GetCurrentProcessId()) throw new InvalidOperationException();
            identity=NativeControls.Identify(handle, (int)pid);
            if(namedIdentity!=null && identity!=namedIdentity) throw new InvalidOperationException();
            using (var process = Process.GetProcessById((int)pid)) {
                title = Title();
                if (String.IsNullOrWhiteSpace(title) || NativeControls.Sensitive(title) ||
                    title.IndexOfAny(new[] { '\r','\n','\t' }) >= 0) throw new InvalidOperationException();
                AppName = process.ProcessName;
                label = index + " · " + AppName;
            }
            if (!SetProp(handle, marker, (IntPtr)1)) throw new InvalidOperationException();
            try {
                if(namedIdentity==null ? !Current() : !Valid() || NativeControls.Identify(handle,(int)pid)!=identity)
                    throw new InvalidOperationException();
            } catch { Dispose(); throw; }
        }
        internal bool StillNamed(string name,uint input) {
            try {
                string resolved;
                return ResolveNamed(name,input,out resolved)==Handle && Valid() && resolved==identity;
            } catch(Exception) { return false; }
        }
        string Title() {
            var name = new StringBuilder(1025);
            GetWindowText(Handle, name, name.Capacity);
            return name.ToString();
        }
        internal bool Valid() {
            return SameWindow() && title.Length < 1024 && Title() == title;
        }
        bool SameWindow() {
            uint actual;
            return GetProp(Handle, marker) == (IntPtr)1 && IsWindowVisible(Handle) && !IsIconic(Handle)
                && GetWindowThreadProcessId(Handle, out actual) == thread && actual == pid;
        }
        internal bool Current() {
            return CurrentIdentity() && Valid();
        }
        internal bool CurrentIdentity() {
            uint owner;
            IntPtr foreground = GetForegroundWindow();
            return GetAncestor(foreground, 2) == Handle && GetWindowThreadProcessId(foreground, out owner) != 0
                && owner == pid && SameWindow();
        }
        internal void Activate() {
            if (Valid() && !Current()) SetForegroundWindow(Handle);
        }
        public override string ToString() { return label; }
        internal string Description { get { return label + " — " + title; } }
        public void Dispose() {
            if (GetProp(Handle, marker) == (IntPtr)1) RemoveProp(Handle, marker);
        }
    }
}
