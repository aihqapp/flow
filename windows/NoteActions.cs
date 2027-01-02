using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace Flow {
    internal sealed class NoteActions : IDisposable {
        const int ExtendedStyle = -20;
        const int Transparent = 0x20, NoActivate = 0x08000000, ToolWindow = 0x80;
        const uint KeepSize = 1, DontActivate = 0x10;
        [DllImport("user32.dll", EntryPoint="GetWindowLongW")]
        static extern int GetWindowLong(IntPtr window, int index);
        [DllImport("user32.dll", EntryPoint="SetWindowLongW")]
        static extern int SetWindowLong(IntPtr window, int index, int value);
        [DllImport("user32.dll")]
        static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
        [StructLayout(LayoutKind.Sequential)]
        struct Bounds {
            public int Left, Top, Right, Bottom;
            internal bool Same(Bounds other) {
                return Left == other.Left && Top == other.Top && Right == other.Right && Bottom == other.Bottom;
            }
        }
        [DllImport("user32.dll")]
        static extern bool GetWindowRect(IntPtr window, out Bounds bounds);

        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
        static readonly uint OwnProcess = (uint)Process.GetCurrentProcess().Id;
        readonly DesktopWindow target;
        readonly string button, selected;
        readonly string[] tabs;
        readonly Rect location;
        readonly Bounds windowBounds;
        readonly Dispatcher dispatcher;
        Window arrow;
        DispatcherTimer watchdog;
        Stopwatch layoutCheck;
        int layoutRevision;
        int used, disposed;

        sealed class Observation {
            internal string Button, Selected;
            internal InvokePattern Invoke;
            internal Rect Location;
            internal string[] Tabs;
            internal AutomationElement Editor;
        }

        NoteActions(DesktopWindow target, Observation observation, Bounds windowBounds, Dispatcher dispatcher) {
            this.target = target;
            button = observation.Button;
            selected = observation.Selected;
            tabs = observation.Tabs;
            location = observation.Location;
            this.windowBounds = windowBounds;
            this.dispatcher = dispatcher;
        }

        internal static NoteActions Point(DesktopWindow target, Func<bool> active) {
            Require(target != null && String.Equals(target.AppName,"notepad",StringComparison.OrdinalIgnoreCase),
                "Open Notepad before asking where to create a note.");
            var observation = Observe(target, active, false, true, false);
            Bounds bounds;
            Require(GetWindowRect(target.Handle, out bounds) && active() && target.Current(),
                "The Notepad window moved or lost focus.");
            var reference = new NoteActions(target, observation, bounds, Application.Current.Dispatcher);
            try {
                reference.dispatcher.Invoke((Action)(() => reference.ShowArrow()));
                Require(active() && target.Current() && reference.WindowUnchanged(),
                    "The Notepad window moved or lost focus.");
                return reference;
            } catch {
                reference.Dispose();
                throw;
            }
        }

        internal string Click(Func<bool> active) {
            Require(Volatile.Read(ref disposed) == 0 && Interlocked.Exchange(ref used, 1) == 0 && WindowUnchanged(),
                "The marked Notepad control changed. Ask where to create a note again.");
            try {
                var before = Observe(target, active, false, true, false);
                Require(Matches(before),
                    "The marked Notepad control changed. Ask where to create a note again.");
                Require(active() && target.Current() && WindowUnchanged() && Volatile.Read(ref disposed) == 0,
                    "The marked Notepad control changed before it could be used.");
                InvokeAndVerify(target, before, active);
                return "I created a blank tab in Notepad.";
            } finally {
                Dispose();
            }
        }

        internal static void CreateBlank(DesktopWindow target, Func<bool> active) {
            var before = Observe(target, active, false, true, false);
            InvokeAndVerify(target, before, active);
        }

        static void InvokeAndVerify(DesktopWindow target, Observation before, Func<bool> active) {
            Require(active() && target.Current(), "The Notepad window moved or lost focus.");
            before.Invoke.Invoke();
            var clock = Stopwatch.StartNew();
            while (active() && target.CurrentIdentity() && clock.ElapsedMilliseconds < 2200) {
                try {
                    var after = Observe(target, active, true, false, true);
                    if (NewSelectedTab(before.Tabs, after.Tabs, after.Selected) &&
                        active() && target.CurrentIdentity() && Empty(after.Editor) && active() && target.CurrentIdentity())
                        return;
                } catch (ElementNotAvailableException) {
                    // The tab strip can be rebuilt while the new tab becomes selected.
                } catch (InvalidOperationException) {
                    // Read back again without dispatching another action.
                }
                Thread.Sleep(60);
            }
            throw new InvalidOperationException("I couldn't verify that Notepad created a blank tab.");
        }

        static bool NewSelectedTab(string[] before, string[] after, string selected) {
            return after.Length == before.Length + 1 && !before.Contains(selected) &&
                before.All(id => after.Contains(id)) && after.Contains(selected);
        }

        static Observation Observe(DesktopWindow target, Func<bool> active, bool identityOnly, bool findButton, bool findEditor) {
            Func<bool> current = () => active() && (identityOnly ? target.CurrentIdentity() : target.Current());
            Require(current(), "Notepad is no longer the current window.");
            var root = AutomationElement.FromHandle(target.Handle);
            var info = root.Current;
            Require(new IntPtr(info.NativeWindowHandle) == target.Handle, "Couldn't verify the Notepad window.");
            var result = new Observation();
            var tabIds = new List<string>();
            var clock = Stopwatch.StartNew();
            var tree = TreeWalker.ControlViewWalker;
            int count = 0;
            Action<AutomationElement,int> visit = null;
            visit = (node, depth) => {
                Require(active() && depth <= 20 && ++count <= 420 && clock.ElapsedMilliseconds < 1800,
                    "Couldn't complete the Notepad control check.");
                var item = node.Current;
                if (item.ProcessId != info.ProcessId) return;
                var type = item.ControlType;
                object raw;
                if (type == ControlType.Edit || type == ControlType.Document) {
                    if (findEditor && !item.IsOffscreen && item.IsEnabled && !item.IsPassword &&
                        node.TryGetCurrentPattern(TextPattern.Pattern, out raw)) {
                        Require(result.Editor == null, "Couldn't identify the new Notepad editor.");
                        result.Editor = node;
                    }
                    return;
                }
                if (type == ControlType.TabItem && node.TryGetCurrentPattern(SelectionItemPattern.Pattern, out raw)) {
                    string id = RuntimeId(node);
                    tabIds.Add(id);
                    if (((SelectionItemPattern)raw).Current.IsSelected) {
                        Require(result.Selected == null, "Couldn't identify the selected Notepad tab.");
                        result.Selected = id;
                    }
                    return;
                }
                if (findButton && type == ControlType.Button && item.IsEnabled && !item.IsOffscreen &&
                    IsNewTab(item.AutomationId,item.Name) && !item.BoundingRectangle.IsEmpty &&
                    item.BoundingRectangle.Width > 0 && item.BoundingRectangle.Height > 0 &&
                    info.BoundingRectangle.Contains(item.BoundingRectangle) &&
                    node.TryGetCurrentPattern(InvokePattern.Pattern, out raw)) {
                    Require(result.Button == null, "Multiple new-tab buttons were found in Notepad.");
                    result.Button = RuntimeId(node);
                    result.Location = item.BoundingRectangle;
                    result.Invoke = (InvokePattern)raw;
                }
                for (var child = tree.GetFirstChild(node); child != null; child = tree.GetNextSibling(child))
                    visit(child, depth + 1);
            };
            visit(root, 0);
            Require(current() && result.Selected != null && tabIds.Count == tabIds.Distinct().Count() &&
                (!findButton || result.Button != null), "Couldn't verify the new-tab button and selected tab in Notepad.");
            result.Tabs = tabIds.ToArray();
            return result;
        }

        static bool IsNewTab(string id, string name) {
            return String.Equals(id, "AddButton", StringComparison.Ordinal) ||
                String.Equals(name, "New tab", StringComparison.OrdinalIgnoreCase) ||
                String.Equals(name, "Add new tab", StringComparison.OrdinalIgnoreCase);
        }

        static string RuntimeId(AutomationElement node) {
            var id = node.GetRuntimeId();
            Require(id != null && id.Length > 0, "Couldn't verify a Notepad control's identity.");
            return String.Join(".", id);
        }

        static bool Empty(AutomationElement document) {
            object raw;
            if (document == null || !document.TryGetCurrentPattern(TextPattern.Pattern, out raw)) return false;
            // RichEdit providers may include a final paragraph terminator.
            string text = ((TextPattern)raw).DocumentRange.GetText(2);
            return text == "" || text == "\r" || text == "\r\n";
        }

        bool WindowUnchanged() {
            Bounds bounds;
            return GetWindowRect(target.Handle, out bounds) && windowBounds.Same(bounds);
        }

        bool Matches(Observation observation) {
            return observation.Button == button && observation.Location == location &&
                observation.Selected == selected && observation.Tabs.SequenceEqual(tabs);
        }

        void CheckLayout() {
            if (layoutCheck != null) {
                if (layoutCheck.ElapsedMilliseconds >= 500) Dispose();
                return;
            }
            int revision = layoutRevision;
            var deadline = layoutCheck = Stopwatch.StartNew();
            ThreadPool.QueueUserWorkItem(delegate {
                Func<bool> active = () => Volatile.Read(ref disposed) == 0 && Volatile.Read(ref used) == 0 &&
                    deadline.ElapsedMilliseconds < 500 && Volatile.Read(ref layoutRevision) == revision;
                bool matches = false;
                try {
                    matches = Matches(Observe(target, active, false, true, false));
                } catch (Exception) {
                    // A disappeared element or blocked provider invalidates this evidence.
                }
                dispatcher.BeginInvoke(DispatcherPriority.Input, (Action)(() => {
                    layoutCheck = null;
                    if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref used) != 0 ||
                        layoutRevision != revision || !target.Current()) return;
                    if (deadline.ElapsedMilliseconds >= 500 || !matches || !WindowUnchanged()) Dispose();
                    else if (!arrow.IsVisible) arrow.Show();
                }));
            });
        }

        void ShowArrow() {
            var pointingLeft = location.Right + 55 <= windowBounds.Right;
            var points = new PointCollection();
            foreach (var point in new[] { new Point(2,17),new Point(15,5),new Point(15,12),
                new Point(32,12),new Point(32,22),new Point(15,22),new Point(15,29) })
                points.Add(pointingLeft ? point : new Point(34-point.X,point.Y));
            arrow = new Window {
                Width = 34, Height = 34, WindowStyle = WindowStyle.None, AllowsTransparency = true,
                Background = Brushes.Transparent, ShowActivated = false, ShowInTaskbar = false,
                Topmost = true, ResizeMode = ResizeMode.NoResize, IsHitTestVisible = false,
                Content = new Polygon { Points = points, Fill = Brushes.DodgerBlue, Stroke = Brushes.White, StrokeThickness = 2 }
            };
            var handle = new WindowInteropHelper(arrow).EnsureHandle();
            int styles = GetWindowLong(handle,ExtendedStyle) | Transparent | NoActivate | ToolWindow;
            SetWindowLong(handle, ExtendedStyle, styles);
            Require((GetWindowLong(handle, ExtendedStyle) & styles) == styles, "Couldn't show a nonactivating arrow.");
            arrow.Show();
            Bounds size;
            Require(GetWindowRect(handle, out size), "Couldn't measure the Notepad arrow.");
            int x = pointingLeft ? (int)location.Right : (int)location.Left - (size.Right-size.Left);
            int y = (int)((location.Top + location.Bottom - (size.Bottom-size.Top)) / 2);
            Require(SetWindowPos(handle, new IntPtr(-1), x, y, 0, 0, KeepSize | DontActivate),
                "Couldn't position the Notepad arrow.");
            watchdog = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(100) };
            var age = Stopwatch.StartNew();
            watchdog.Tick += delegate {
                if (Volatile.Read(ref disposed) != 0) return;
                if (Volatile.Read(ref used) != 0) {
                    if (arrow.IsVisible) arrow.Hide();
                    return;
                }
                if (age.ElapsedMilliseconds >= 30000 || !target.Valid() || !WindowUnchanged()) {
                    Dispose();
                    return;
                }
                if (target.Current()) {
                    CheckLayout();
                } else {
                    Interlocked.Increment(ref layoutRevision);
                    uint pid;
                    GetWindowThreadProcessId(DesktopWindow.GetForegroundWindow(), out pid);
                    if (pid != OwnProcess) Dispose();
                    else if (arrow.IsVisible) arrow.Hide();
                }
            };
            watchdog.Start();
        }

        public void Dispose() {
            if (Interlocked.Exchange(ref disposed, 1) != 0) return;
            Action clear = () => {
                if (watchdog != null) watchdog.Stop();
                if (arrow != null) arrow.Close();
            };
            if (dispatcher.CheckAccess()) clear();
            else dispatcher.BeginInvoke(clear);
        }

        static void Require(bool condition, string message) {
            if (!condition) throw new InvalidOperationException(message);
        }
    }
}
