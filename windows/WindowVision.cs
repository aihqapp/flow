using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Security.Principal;
using System.Text;
using System.Windows.Automation;
using Windows.Graphics.Imaging;
using Windows.Media.Ocr;

namespace Flow
{
    // Read-only observations. Image coordinates never authorize input.
    internal static class WindowVision
    {
        internal sealed class Refused : Exception
        {
            internal Refused(string message) : base(message) {}
        }

        [StructLayout(LayoutKind.Sequential)]
        struct Rect { public int Left, Top, Right, Bottom; }

        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint flags);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
        [DllImport("user32.dll")] static extern bool GetWindowDisplayAffinity(IntPtr window, out uint affinity);
        [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, out Rect rect);
        [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
        [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
        [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr process, uint rights, out IntPtr token);
        [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr token, int type, out int value, int length, out int size);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

        static void Require(bool ok)
        {
            if (!ok) throw new Refused("Choose a stable foreground window with only read-only controls.");
        }

        static void CheckOwner(Process process)
        {
            using (var self = Process.GetCurrentProcess())
                Require(self.Id != process.Id && process.SessionId == self.SessionId && self.SessionId != 0);
            IntPtr token;
            Require(OpenProcessToken(process.Handle, 8 /* TOKEN_QUERY */, out token));
            try {
                int elevated, size;
                Require(GetTokenInformation(token, 20 /* TokenElevation */, out elevated, 4, out size) &&
                    size == 4 && elevated == 0);
                using (var owner = new WindowsIdentity(token))
                using (var user = WindowsIdentity.GetCurrent())
                    Require(user.User != null && user.User.Equals(owner.User));
            } finally { CloseHandle(token); }
        }

        // Never request an edit's name, text or value. Reject documents, web
        // views, unsupported controls and inconsistent provider trees.
        static bool Inspect(AutomationElement node, int pid, int depth, ref int budget, StringBuilder shape, Func<bool> active)
        {
            Require(active() && depth <= 16 && --budget >= 0);
            var current = node.Current;
            var role = current.ControlType;
            Require(current.ProcessId == pid && !current.IsPassword);
            bool content = role == ControlType.Text || role == ControlType.Button || role == ControlType.CheckBox ||
                role == ControlType.RadioButton || role == ControlType.ProgressBar || role == ControlType.Image;
            if (depth == 0) Require(role == ControlType.Window);
            else {
                Require(content || role == ControlType.Group || role == ControlType.Pane || role == ControlType.StatusBar ||
                    role == ControlType.TitleBar || role == ControlType.MenuBar || role == ControlType.MenuItem ||
                    role == ControlType.Separator || role == ControlType.ToolBar || role == ControlType.ScrollBar ||
                    role == ControlType.Thumb);
                object value;
                if (node.TryGetCurrentPattern(ValuePattern.Pattern, out value))
                    Require(((ValuePattern)value).Current.IsReadOnly);
            }
            shape.Append(role.Id).Append('/').Append(current.NativeWindowHandle).Append('/')
                .Append(current.BoundingRectangle).Append('(');
            var walker = TreeWalker.RawViewWalker;
            for (var child = walker.GetFirstChild(node); child != null; child = walker.GetNextSibling(child))
                content |= Inspect(child, pid, depth + 1, ref budget, shape, active);
            shape.Append(')');
            return content && role != ControlType.TitleBar;
        }

        static void CheckFocus(IntPtr hwnd, Process process, uint thread, Size expected)
        {
            int pid;
            uint affinity;
            Rect bounds;
            Require(!process.HasExited && GetForegroundWindow() == hwnd && GetAncestor(hwnd, 2) == hwnd &&
                GetWindowThreadProcessId(hwnd, out pid) == thread && pid == process.Id &&
                IsWindowVisible(hwnd) && !IsIconic(hwnd) && GetWindowDisplayAffinity(hwnd, out affinity) &&
                affinity == 0 && GetClientRect(hwnd, out bounds) &&
                bounds.Right == expected.Width && bounds.Bottom == expected.Height);
        }

        static string Shape(IntPtr hwnd, Process process, uint thread, Size size, Func<bool> active)
        {
            CheckFocus(hwnd, process, thread, size);
            var root = AutomationElement.FromHandle(hwnd);
            Require(root.Current.NativeWindowHandle == hwnd.ToInt32());
            string framework = root.Current.FrameworkId;
            Require(framework == "Win32" || framework == "WinForm" || framework == "WPF");
            Require(!root.Current.ClassName.StartsWith("Chrome_", StringComparison.OrdinalIgnoreCase));
            int budget = 256;
            var shape = new StringBuilder();
            Require(Inspect(root, process.Id, 0, ref budget, shape, active));
            CheckFocus(hwnd, process, thread, size);
            return shape.ToString();
        }

        // Ask only the selected window to draw its own client area into a
        // private bitmap. Never substitute desktop pixels on failure.
        static void Render(IntPtr hwnd, Size size, byte[] pixels, Func<bool> active)
        {
            using (var bitmap = new Bitmap(size.Width, size.Height, PixelFormat.Format32bppArgb)) {
                using (var graphics = Graphics.FromImage(bitmap)) {
                    graphics.Clear(Color.White);
                    var dc = graphics.GetHdc();
                    try { Require(active() && PrintWindow(hwnd, dc, 3 /* CLIENTONLY | RENDERFULLCONTENT */)); }
                    finally { graphics.ReleaseHdc(dc); }
                }
                var data = bitmap.LockBits(new Rectangle(Point.Empty, size), ImageLockMode.ReadOnly, bitmap.PixelFormat);
                try {
                    Require(data.Stride == size.Width * 4);
                    Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);
                } finally { bitmap.UnlockBits(data); }
            }
        }

        static string Describe(byte[] pixels, Size size, string find, Func<bool> active, bool imageOnly)
        {
            var engine = OcrEngine.TryCreateFromUserProfileLanguages();
            if (engine == null) throw new Refused("Install Windows OCR for a preferred language.");
            using (var image = SoftwareBitmap.CreateCopyFromBuffer(pixels.AsBuffer(), BitmapPixelFormat.Bgra8,
                size.Width, size.Height, BitmapAlphaMode.Ignore)) {
                Require(active());
                var result = engine.RecognizeAsync(image).AsTask().GetAwaiter().GetResult();
                Require(active());
                var output = new StringBuilder();
                var rawText = new StringBuilder();
                foreach (var line in result.Lines) {
                    if (line.Words.Count == 0 || String.IsNullOrWhiteSpace(line.Text)) continue;
                    rawText.AppendLine(line.Text);
                    if (imageOnly) continue; // Scan the whole frame, even beyond the local report limit.
                    if (find != null && line.Text.IndexOf(find, StringComparison.OrdinalIgnoreCase) < 0) continue;
                    var bounds = line.Words[0].BoundingRect;
                    foreach (var word in line.Words) bounds.Union(word.BoundingRect);
                    if (find != null) {
                        double x = (bounds.X + bounds.Width / 2) / size.Width;
                        double y = (bounds.Y + bounds.Height / 2) / size.Height;
                        output.Append(y < 0.333 ? "Upper " : y > 0.667 ? "Lower " : "Middle ");
                        output.Append(x < 0.333 ? "left" : x > 0.667 ? "right" : "center").Append(" · ");
                    }
                    output.AppendFormat(CultureInfo.InvariantCulture, "[{0:0}, {1:0} · {2:0} × {3:0}]  ",
                        bounds.X, bounds.Y, bounds.Width, bounds.Height);
                    output.AppendLine(line.Text);
                    if (output.Length >= 8000) { output.AppendLine("…"); break; }
                }
                Require(!NativeControls.Sensitive(rawText.ToString()));
                if (imageOnly) return "";
                if (output.Length == 0) throw new Refused(find == null ? "No readable text in this window." : "No matching text recognized.");
                return String.Format(CultureInfo.InvariantCulture,
                    "Local OCR · {0} × {1} pixels · line position and size\n{2}", size.Width, size.Height, output);
            }
        }

        internal static string Read(IntPtr hwnd)
        {
            return Find(hwnd, null, () => GetForegroundWindow() == hwnd);
        }

        internal static string Find(IntPtr hwnd, string find, Func<bool> active)
        {
            return Capture(hwnd, find, active, null);
        }

        internal static byte[] Snapshot(IntPtr hwnd, Func<bool> active)
        {
            byte[] png = null;
            Capture(hwnd, null, active, (pixels, size) => {
                // PrintWindow may leave alpha undefined. Preview and send the
                // same opaque pixels seen by the OCR check, without metadata.
                var source = System.Windows.Media.Imaging.BitmapSource.Create(size.Width, size.Height, 96, 96,
                    System.Windows.Media.PixelFormats.Bgr32, null, pixels, size.Width * 4);
                for (double scale = 1; scale >= 0.25; scale *= 0.75) {
                    Require(active());
                    var image = scale == 1 ? source : new System.Windows.Media.Imaging.TransformedBitmap(
                        source, new System.Windows.Media.ScaleTransform(scale, scale));
                    var encoder = new System.Windows.Media.Imaging.PngBitmapEncoder();
                    encoder.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(image));
                    using (var stream = new System.IO.MemoryStream()) {
                        encoder.Save(stream);
                        if (stream.Length > 1400000) continue;
                        png = stream.ToArray();
                        return;
                    }
                }
                throw new Refused("Choose a smaller window for visual questions.");
            });
            return png;
        }

        static string Capture(IntPtr hwnd, string find, Func<bool> active, Action<byte[], Size> snapshot)
        {
            Require(active() && hwnd != IntPtr.Zero && hwnd == GetForegroundWindow());
            int pid;
            uint thread = GetWindowThreadProcessId(hwnd, out pid);
            Require(thread != 0 && pid > 0);
            IntPtr previous = SetThreadDpiAwarenessContext(new IntPtr(-4)); // per-monitor v2
            Require(previous != IntPtr.Zero);
            try {
                using (var process = Process.GetProcessById(pid)) {
                    CheckOwner(process);
                    string identity = NativeControls.Identify(hwnd, pid);
                    Rect bounds;
                    Require(GetClientRect(hwnd, out bounds));
                    var size = new Size(bounds.Right, bounds.Bottom);
                    Require(size.Width > 0 && size.Height > 0 && size.Width <= OcrEngine.MaxImageDimension &&
                        size.Height <= OcrEngine.MaxImageDimension && (long)size.Width * size.Height <= 10000000);
                    var shape = Shape(hwnd, process, thread, size, active);
                    var pixels = new byte[size.Width * size.Height * 4];
                    try {
                        CheckFocus(hwnd, process, thread, size);
                        Render(hwnd, size, pixels, active);
                        Require(shape == Shape(hwnd, process, thread, size, active));
                        string report = Describe(pixels, size, find, active, snapshot != null);
                        Require(shape == Shape(hwnd, process, thread, size, active));
                        Require(identity == NativeControls.Identify(hwnd, pid));
                        if (snapshot != null) snapshot(pixels, size);
                        return report;
                    } finally { Array.Clear(pixels, 0, pixels.Length); }
                }
            } finally { SetThreadDpiAwarenessContext(previous); }
        }
    }
}
