using System;
using System.Diagnostics;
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
        readonly uint pid, thread;
        readonly string marker = "Flow.Selection." + Guid.NewGuid().ToString("N");
        readonly string title, label;
        internal DesktopWindow(IntPtr handle, int index)
        {
            Handle = handle;
            thread = GetWindowThreadProcessId(handle, out pid);
            if (thread == 0 || pid == GetCurrentProcessId()) throw new InvalidOperationException();
            NativeControls.Identify(handle, (int)pid);
            using (var process = Process.GetProcessById((int)pid)) {
                title = Title();
                if (String.IsNullOrWhiteSpace(title) || NativeControls.Sensitive(title) ||
                    title.IndexOfAny(new[] { '\r','\n','\t' }) >= 0) throw new InvalidOperationException();
                label = index + " · " + process.ProcessName;
            }
            if (!SetProp(handle, marker, (IntPtr)1)) throw new InvalidOperationException();
            if (!Current()) { Dispose(); throw new InvalidOperationException(); }
        }
        string Title() {
            var name = new StringBuilder(1025);
            GetWindowText(Handle, name, name.Capacity);
            return name.ToString();
        }
        internal bool Valid() {
            uint actual;
            return GetProp(Handle, marker) == (IntPtr)1 && IsWindowVisible(Handle) && !IsIconic(Handle)
                && GetWindowThreadProcessId(Handle, out actual) == thread && actual == pid
                && title.Length < 1024 && Title() == title;
        }
        internal bool Current() {
            uint owner;
            IntPtr foreground = GetForegroundWindow();
            return GetAncestor(foreground, 2) == Handle && GetWindowThreadProcessId(foreground, out owner) != 0
                && owner == pid && Valid();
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
