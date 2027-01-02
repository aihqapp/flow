using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows;
using System.Windows.Automation;

namespace Flow {
    // Never retain UI Automation objects or the contents of an editable field across reviews.
    internal sealed class NativeControl {
        public string Label { get; private set; }
        public string Kind { get; private set; }
        public bool Editable { get { return Kind == "Edit"; } }
        internal readonly string Key, State;
        internal string Context;
        internal int Used;
        internal NativeControl(string label, string kind, string key, string state) {
            Label = label; Kind = kind; Key = key; State = state;
        }
        public override string ToString() { return Kind + " · " + Label; }
    }

    internal static class NativeControls {
        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint mode);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
        [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr h);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder text, int limit);
        [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr process, int access, out IntPtr token);
        [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr token, int info, out int value, int size, out int length);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

        static readonly Regex Restricted = new Regex(
            @"password|passcode|passphrase|securetext|secret|credential|authtoken|apikey|accesstoken|privatekey|recoveryphrase|seedphrase|verificationcode|securitycode|authenticator|onetime|signin|login|billing|checkout|payment|creditcard|debitcard|cardnumber|banking|accountnumber|routingnumber|socialsecurity|privatebrowsing|privatewindow|privatetab|incognito|inprivate|bitwarden|dashlane|keepass|lastpass|enpass|ledgerlive|nordpass|protonpass|onepassword|agilebits|paypal|venmo|coinbase|netbanking|robinhood|wellsfargo|bankofamerica|capitalone|americanexpress|citibank|vanguard|schwab|fidelity|chasecom|stripecom|wisecom|openrouterai|accountsgooglecom|consoleanthropiccom|hdfcbank|icicibank|keychainaccess|authy|trezor|exodus");
        internal static bool Sensitive(string value) {
            if (String.IsNullOrEmpty(value)) return false;
            if (value.Length > 4096) return true;
            string lower = value.Normalize(NormalizationForm.FormKC).ToLowerInvariant();
            return Restricted.IsMatch(Regex.Replace(lower, @"[^a-z0-9]", "")) ||
                Regex.IsMatch(lower, @"\b(pin|cvv|cvc|otp|2fa|mfa|ssn|token|bearer)\b|(?:[0-9][ -]?){12}|(?:sk[-_]|gsk_|github_pat_|gh[pousr]_|akia|asia|xox[baprs]-)[a-z0-9_-]{10}") ||
                Regex.IsMatch(lower, @"[\p{Cf}\x00-\x08\x0b\x0c\x0e-\x1f]");
        }
        static void Require(bool condition) {
            if (!condition) throw new InvalidOperationException("Unavailable, protected or changed target. Review the window again.");
        }
        static string Hash(string text) {
            using (var sha = SHA256.Create()) return Convert.ToBase64String(sha.ComputeHash(Encoding.UTF8.GetBytes(text)));
        }
        static int Foreground(IntPtr h) {
            int pid;
            // WinForms pattern providers can make a child HWND the foreground
            // window. GA_ROOT excludes owned popups and separate top-level windows.
            IntPtr foreground = GetForegroundWindow();
            Require(h != IntPtr.Zero && h == GetAncestor(foreground, 2) && h == GetAncestor(h, 2) &&
                IsWindowEnabled(h) && IsWindowVisible(h) && !IsIconic(h));
            uint thread = GetWindowThreadProcessId(h, out pid);
            int owner;
            Require(thread != 0 && pid > 0 && GetWindowThreadProcessId(foreground, out owner) != 0 && owner == pid);
            return pid;
        }
        internal static string Identify(IntPtr h, int pid) {
            using (var self = Process.GetCurrentProcess())
            using (var app = Process.GetProcessById(pid)) {
                Require(pid != self.Id && self.SessionId == app.SessionId && !Sensitive(app.ProcessName));
                Require(!Regex.IsMatch(app.ProcessName.ToLowerInvariant(),
                    @"^(chrome|msedge|msedgewebview2|brave|opera|firefox|iexplore|flowworkspace|flowvoice|consent|logonui)$"));
                IntPtr token;
                Require(OpenProcessToken(app.Handle, 8, out token));
                try {
                    int elevated, length;
                    Require(GetTokenInformation(token, 20, out elevated, sizeof(int), out length) && elevated == 0);
                    using (var identity = new WindowsIdentity(token))
                    using (var me = WindowsIdentity.GetCurrent()) Require(me.User != null && me.User.Equals(identity.User));
                } finally { CloseHandle(token); }
                var title = new StringBuilder(1025);
                int n = GetWindowText(h, title, title.Capacity);
                Require(n > 0 && n < title.Capacity - 1 && !Sensitive(title.ToString()));
                return h + "/" + pid + "/" + app.StartTime.ToUniversalTime().Ticks + "/" + Hash(title.ToString());
            }
        }
        sealed class Candidate {
            internal NativeControl Control;
            internal object Pattern;
        }
        static string Id(AutomationElement node) {
            int[] ids = node.GetRuntimeId();
            Require(ids != null && ids.Length > 0);
            return String.Join(".", ids);
        }
        // Bind review to the rest of the form too. A button can retain its
        // identity even after the recipient or selected record has changed.
        static void CaptureContext(AutomationElement node, string key, StringBuilder context, Func<bool> active) {
            var info = node.Current;
            context.Append(Hash(key)).Append(info.IsEnabled).Append(info.IsOffscreen)
                .Append(info.BoundingRectangle).Append(Hash(info.HelpText ?? ""));
            object raw;
            if (node.TryGetCurrentPattern(ValuePattern.Pattern, out raw)) {
                var pattern = ((ValuePattern)raw).Current;
                Require(active() && !info.IsPassword);
                string text = pattern.Value;
                Require(text != null && !Sensitive(text));
                context.Append(pattern.IsReadOnly).Append(Hash(text));
            } else Require(info.ControlType != ControlType.Edit);
            if (node.TryGetCurrentPattern(SelectionItemPattern.Pattern, out raw))
                context.Append(((SelectionItemPattern)raw).Current.IsSelected);
            if (node.TryGetCurrentPattern(TogglePattern.Pattern, out raw))
                context.Append(((TogglePattern)raw).Current.ToggleState);
            if (node.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out raw))
                context.Append(((ExpandCollapsePattern)raw).Current.ExpandCollapseState);
            context.Append(';');
        }
        static void Visit(AutomationElement node, int pid, string path, Rect bounds, List<Candidate> items,
                          int depth, ref int count, Stopwatch clock, StringBuilder context, Func<bool> active) {
            Require(active() && depth < 18 && ++count <= 320 && clock.ElapsedMilliseconds < 6000);
            var info = node.Current;
            Require(info.ProcessId == pid && !info.IsPassword);
            ControlType type = info.ControlType;
            string name = (info.Name ?? "").Trim();
            string id = info.AutomationId ?? "";
            Require(!Sensitive(name) && !Sensitive(id) && !Sensitive(info.HelpText));
            if (info.LabeledBy != null) Require(!Sensitive(info.LabeledBy.Current.Name));
            Require(type != ControlType.Document && type != ControlType.Custom);
            Rect rect = info.BoundingRectangle;
            string key = path + "/" + Id(node) + "/" + type.Id + "/" + Hash(id) + "/" + Hash(name);
            CaptureContext(node, key, context, active);
            if (!info.IsOffscreen && info.IsEnabled && rect.Width > 0 && rect.Height > 0 && bounds.Contains(rect) &&
                name.Length > 0 && name.Length <= 128 && !name.Any(Char.IsControl)) {
                object raw = null;
                string kind = null, state = "";
                if (type == ControlType.Edit && node.TryGetCurrentPattern(ValuePattern.Pattern, out raw)) {
                    var edit = ((ValuePattern)raw).Current;
                    if (!edit.IsReadOnly) {
                        Require(active() && !info.IsPassword);
                        string value = edit.Value;
                        Require(value != null && !Sensitive(value));
                        if (value.Length == 0 || name != value.Trim()) {
                            kind = "Edit";
                            state = Hash(value);
                        }
                    }
                } else if ((type == ControlType.CheckBox || type == ControlType.Button) &&
                           node.TryGetCurrentPattern(TogglePattern.Pattern, out raw)) {
                    var current = ((TogglePattern)raw).Current.ToggleState;
                    if (current != ToggleState.Indeterminate) { kind = "Toggle"; state = current.ToString(); }
                } else if (type == ControlType.Button && node.TryGetCurrentPattern(InvokePattern.Pattern, out raw)) {
                    kind = "Button";
                } else if ((type == ControlType.TabItem || type == ControlType.ListItem || type == ControlType.RadioButton) &&
                           node.TryGetCurrentPattern(SelectionItemPattern.Pattern, out raw)) {
                    kind = "Select"; state = ((SelectionItemPattern)raw).Current.IsSelected.ToString();
                } else if (type == ControlType.ComboBox && node.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out raw)) {
                    var current = ((ExpandCollapsePattern)raw).Current.ExpandCollapseState;
                    if (current == ExpandCollapseState.Collapsed) kind = "Expand";
                    if (current == ExpandCollapseState.Expanded) kind = "Collapse";
                }
                if (kind != null) {
                    Require(items.Count < 80);
                    items.Add(new Candidate { Control = new NativeControl(name, kind, key, state), Pattern = raw });
                }
            }
            if (type == ControlType.Edit || type == ControlType.TitleBar) return;
            var tree = TreeWalker.ControlViewWalker;
            for (var child = tree.GetFirstChild(node); child != null; child = tree.GetNextSibling(child))
                Visit(child, pid, key, bounds, items, depth + 1, ref count, clock, context, active);
        }
        static List<Candidate> Observe(IntPtr hwnd, Func<bool> active, bool includeDuplicates = false) {
            Require(active());
            int pid = Foreground(hwnd);
            string identity = Identify(hwnd, pid);
            var root = AutomationElement.FromHandle(hwnd);
            Require(root.Current.NativeWindowHandle == hwnd.ToInt32());
            var items = new List<Candidate>();
            int count = 0;
            var context = new StringBuilder();
            Visit(root, pid, identity, root.Current.BoundingRectangle, items, 0, ref count, Stopwatch.StartNew(), context, active);
            string snapshot = Hash(context.ToString());
            foreach (var item in items) item.Control.Context = snapshot;
            Require(Foreground(hwnd) == pid && Identify(hwnd, pid) == identity);
            if (includeDuplicates) return items;
            return items.Where(a => items.Count(b => String.Equals(a.Control.Label, b.Control.Label,
                StringComparison.OrdinalIgnoreCase) && a.Control.Kind == b.Control.Kind) == 1).ToList();
        }
        public static List<NativeControl> List(IntPtr hwnd, Func<bool> active) {
            return Observe(hwnd, active).Select(c => c.Control).ToList();
        }
        internal static NativeControl[] Matches(IntPtr hwnd, string label, Func<bool> active) {
            return Observe(hwnd,active,true).Select(c=>c.Control)
                .Where(c=>String.Equals(c.Label,label,StringComparison.OrdinalIgnoreCase)).ToArray();
        }
        static Candidate Resolve(IntPtr hwnd, NativeControl control, Func<bool> active) {
            Candidate item = Observe(hwnd, active).SingleOrDefault(c => c.Control.Key == control.Key && c.Control.Kind == control.Kind);
            Require(item != null && item.Control.State == control.State && item.Control.Context == control.Context);
            return item;
        }
        public static string Read(IntPtr hwnd, NativeControl control, Func<bool> active) {
            Require(control.Editable && control.Used == 0);
            var field = (ValuePattern)Resolve(hwnd, control, active).Pattern;
            Require(active());
            string text = field.Current.Value;
            Require(text != null && !Sensitive(text) && Hash(text) == control.State);
            Foreground(hwnd);
            return text;
        }
        public static string Apply(IntPtr hwnd, NativeControl control, string value, Func<bool> active) {
            Require(Interlocked.Exchange(ref control.Used, 1) == 0 && active());
            Require(control.Editable ? !String.IsNullOrWhiteSpace(value) && !Sensitive(value) : String.IsNullOrEmpty(value));
            object raw = Resolve(hwnd, control, active).Pattern;
            Require(active());
            if (control.Editable) {
                var field = ((ValuePattern)raw).Current;
                Require(!field.IsReadOnly && active() && Hash(field.Value) == control.State);
            } else if (control.Kind == "Toggle") {
                Require(((TogglePattern)raw).Current.ToggleState.ToString() == control.State);
            } else if (control.Kind == "Select") {
                Require(((SelectionItemPattern)raw).Current.IsSelected.ToString() == control.State);
            }
            Foreground(hwnd);
            Require(active());
            try {
                switch (control.Kind) {
                    case "Edit": ((ValuePattern)raw).SetValue(value); break;
                    case "Toggle": ((TogglePattern)raw).Toggle(); break;
                    case "Select": ((SelectionItemPattern)raw).Select(); break;
                    case "Button": ((InvokePattern)raw).Invoke(); return "Invoked. Effect unconfirmed.";
                    case "Expand": ((ExpandCollapsePattern)raw).Expand(); break;
                    case "Collapse": ((ExpandCollapsePattern)raw).Collapse(); break;
                    default: throw new InvalidOperationException();
                }
                for (int attempt = 0; attempt < 3 && active(); attempt++) {
                    if (attempt > 0) Thread.Sleep(80);
                    var result = List(hwnd, active).SingleOrDefault(c => c.Key == control.Key);
                    if (result == null) break;
                    bool verified = (control.Editable && result.Editable && result.State == Hash(value)) ||
                        (control.Kind == "Toggle" && result.Kind == "Toggle" && result.State != control.State) ||
                        (control.Kind == "Select" && result.Kind == "Select" && result.State == "True") ||
                        (control.Kind == "Expand" && result.Kind == "Collapse") ||
                        (control.Kind == "Collapse" && result.Kind == "Expand");
                    if (verified) return "Verified " + control.Kind + " · " + control.Label;
                }
            } catch (Exception) { }
            return "Effect unconfirmed. Check the window before continuing.";
        }
    }
}
