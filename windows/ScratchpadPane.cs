using System;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Web.Script.Serialization;
using Microsoft.Win32;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Threading;

namespace Flow
{
    public static partial class Kit
    {
        const string ScratchpadPreference = "ScratchpadDrafts";

        internal static bool TryReadScratchpad(out string value)
        {
            value = "";
            if (IsFixture) return true;
            try {
                object stored = Registry.GetValue(Preferences, ScratchpadPreference, null);
                if (stored == null) return true;
                value = Encoding.UTF8.GetString(ProtectedData.Unprotect(
                    (byte[])stored, null, DataProtectionScope.CurrentUser));
                return true;
            } catch (Exception) { return false; }
        }

        internal static bool TryWriteScratchpad(string expected, string value)
        {
            if (IsFixture) return true;
            try {
                byte[] encrypted = ProtectedData.Protect(Encoding.UTF8.GetBytes(value), null, DataProtectionScope.CurrentUser);
                // Installations share HKCU. A stale autosave must not recreate deleted drafts.
                string sid;
                using (var user = System.Security.Principal.WindowsIdentity.GetCurrent()) sid = user.User.Value;
                using (var gate = new System.Threading.Mutex(false, @"Global\FlowScratchpad-" + sid)) {
                    try { if (!gate.WaitOne(0)) return false; }
                    catch (System.Threading.AbandonedMutexException) { }
                    try {
                        string current;
                        if (!TryReadScratchpad(out current) || current != expected) return false;
                        Registry.SetValue(Preferences, ScratchpadPreference, encrypted, RegistryValueKind.Binary);
                    } finally { gate.ReleaseMutex(); }
                }
                return true;
            } catch (Exception) { return false; }
        }
    }

    internal sealed class ScratchpadPane : UserControl
    {
        const int DraftLimit = 5;
        readonly TabControl tabs = new TabControl();
        readonly TextBlock status = Kit.Label("", 12);
        readonly DispatcherTimer autosave = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(450) };
        readonly JavaScriptSerializer serializer = new JavaScriptSerializer { MaxJsonLength = Int32.MaxValue };
        string baseline;
        bool restoring = true, dirty, loadFailed, saveFailed;
        sealed class Draft
        {
            public int Number { get; set; }
            public string Text { get; set; }
        }

        sealed class Snapshot
        {
            public Draft[] Drafts { get; set; }
            public int Selected { get; set; }
        }
        readonly Button add, copy, clear, close, transform;
        internal Action<string> OpenTransforms { get; set; }
        const string TabLayout = @"
<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='TabControl'>
 <StackPanel>
  <WrapPanel Margin='0,0,0,22'>
   <TabPanel IsItemsHost='True'/>
   <ContentPresenter Content='{TemplateBinding Tag}'/>
  </WrapPanel>
  <Border CornerRadius='7' BorderThickness='1' BorderBrush='{TemplateBinding BorderBrush}'>
   <ContentPresenter Name='PART_SelectedContentHost' ContentSource='SelectedContent'/>
  </Border>
 </StackPanel>
</ControlTemplate>";
        const string TabItemLayout = @"
<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='TabItem'>
 <Border Name='frame' CornerRadius='7' BorderThickness='1' BorderBrush='{TemplateBinding BorderBrush}'
         Background='{TemplateBinding Background}' Padding='10,6' MinHeight='32'>
  <ContentPresenter ContentSource='Header' VerticalAlignment='Center'/>
 </Border>
 <ControlTemplate.Triggers>
  <Trigger Property='IsSelected' Value='True'>
   <Setter TargetName='frame' Property='Background' Value='{Binding Tag, RelativeSource={RelativeSource TemplatedParent}}'/>
  </Trigger>
  <Trigger Property='IsKeyboardFocused' Value='True'>
   <Setter TargetName='frame' Property='BorderBrush' Value='{Binding Foreground, RelativeSource={RelativeSource TemplatedParent}}'/>
  </Trigger>
 </ControlTemplate.Triggers>
</ControlTemplate>";
        int nextDraft = 1;

        internal ScratchpadPane()
        {
            var layout = new StackPanel { Margin = new Thickness(16,10,16,20), Background = Kit.Paper };
            Content = new ScrollViewer { Content = layout, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
            var heading = Kit.Label("Scratchpad", 22, true);
            heading.Margin = new Thickness(0,0,0,16);
            layout.Children.Add(heading);
            layout.Children.Add(new Border { Height = 1, Background = Kit.Edge, Margin = new Thickness(0,0,0,10) });
            add = Kit.Btn("New draft", delegate { AddDraft(true); });
            add.ToolTip = "Open another draft (Ctrl + N)";
            add.Margin = new Thickness(0);
            tabs.Tag = add;
            tabs.Template = (ControlTemplate)XamlReader.Parse(TabLayout);
            tabs.BorderBrush = Kit.Edge;
            AutomationProperties.SetName(tabs, "Scratchpad drafts");
            layout.Children.Add(tabs);
            var actions = new WrapPanel { Margin = new Thickness(0,22,0,24) };
            copy = Kit.Btn("Copy", CopyDraft, true);
            transform = Kit.Btn("Open in Transforms", delegate {
                var editor = Editor();
                if (editor != null && OpenTransforms != null) OpenTransforms(editor.Text);
            });
            clear = Kit.Btn("Clear", ClearDraft);
            close = Kit.Btn("Close draft", CloseDraft);
            foreach (var button in new[] { copy, transform, close, clear }) {
                button.Margin = new Thickness(0,0,7,5);
                actions.Children.Add(button);
            }
            layout.Children.Add(actions);
            status.Margin = new Thickness(16,0,0,0);
            status.Foreground = Kit.Muted;
            layout.Children.Add(status);
            Loaded += delegate { ShowStatus(); };
            tabs.SelectionChanged += delegate { QueueSave(); ShowStatus(); };
            autosave.Tick += delegate { SaveDrafts(); };
            Unloaded += delegate { SaveDrafts(); };
            PreviewKeyDown += delegate(object sender, KeyEventArgs e) {
                if (e.Key != Key.N || Keyboard.Modifiers != ModifierKeys.Control || !add.IsEnabled) return;
                e.Handled = true;
                AddDraft(true);
            };
            RestoreDrafts();
            if (tabs.Items.Count == 0) AddDraft(false);
            restoring = false;
            ShowStatus();
        }

        TextBox Editor()
        {
            var tab = tabs.SelectedItem as TabItem;
            return tab == null ? null : tab.Content as TextBox;
        }

        void AddDraft(bool focus, Draft saved = null)
        {
            if (tabs.Items.Count >= DraftLimit) return;
            int number = saved == null ? nextDraft++ : saved.Number;
            string label = "Draft " + number;
            var header = Kit.Label(label, 13);
            header.MaxWidth = 96;
            header.Margin = new Thickness(0);
            header.FontWeight = FontWeights.SemiBold;
            header.TextWrapping = TextWrapping.NoWrap;
            header.TextTrimming = TextTrimming.CharacterEllipsis;
            var editor = Kit.Field("Type or dictate…", true);
            editor.Margin = new Thickness(0);
            editor.Padding = new Thickness(13,10,13,10);
            editor.BorderThickness = new Thickness(0);
            editor.FontSize = 14;
            editor.Height = 243;
            editor.AcceptsReturn = true;
            AutomationProperties.SetName(editor, "Scratchpad draft");
            var tab = new TabItem {
                Header = header, Content = editor, DataContext = number, Margin = new Thickness(0,0,5,0),
                Background = Kit.Pair("#F5F5F8", "#242424"), Foreground = Kit.Ink,
                BorderBrush = Kit.Edge, Tag = Kit.Pair("#E1E0E7", "#555555"),
                Template = (ControlTemplate)XamlReader.Parse(TabItemLayout)
            };
            AutomationProperties.SetName(tab, label);
            editor.TextChanged += delegate {
                string text = editor.Text.Trim();
                int end = text.IndexOfAny(new[] { '\r','\n' });
                header.Text = text.Length == 0 ? label : end < 0 ? text : text.Substring(0,end);
                QueueSave();
                ShowStatus();
            };
            if (saved != null) editor.Text = saved.Text;
            tabs.Items.Add(tab);
            tabs.SelectedItem = tab;
            ShowStatus();
            if (focus) editor.Focus();
        }

        void ShowStatus(string message = null)
        {
            var editor = Editor();
            bool hasText = editor != null && editor.Text.Length > 0;
            add.IsEnabled = tabs.Items.Count < DraftLimit;
            copy.IsEnabled = hasText;
            transform.IsEnabled = hasText && OpenTransforms != null;
            transform.Visibility = OpenTransforms == null ? Visibility.Collapsed : Visibility.Visible;
            clear.IsEnabled = hasText;
            close.IsEnabled = editor != null;
            status.Text = loadFailed ? "Stored drafts couldn’t be opened. Changes won’t replace them." :
                saveFailed ? "Drafts couldn’t be saved. Flow will retry on the next edit or when closing." :
                message ?? "Flow saves up to five drafts on this PC.";
        }

        void CopyDraft()
        {
            var editor = Editor();
            if (editor == null || editor.Text.Length == 0) return;
            try {
                Clipboard.SetText(editor.Text);
                ShowStatus("Draft copied.");
            } catch (ExternalException) {
                ShowStatus("Clipboard is busy. Try copying again.");
            }
        }

        void ClearDraft()
        {
            var editor = Editor();
            if (editor == null) return;
            editor.SelectAll();
            editor.SelectedText = "";
            editor.Focus();
        }

        void RestoreDrafts()
        {
            string stored;
            if (!Kit.TryReadScratchpad(out stored)) { loadFailed = true; return; }
            baseline = stored;
            if (stored.Length == 0) return;
            Snapshot snapshot;
            try { snapshot = serializer.Deserialize<Snapshot>(stored); }
            catch (Exception) { loadFailed = true; return; }

            if (snapshot == null || snapshot.Drafts == null || snapshot.Drafts.Length == 0 ||
                snapshot.Drafts.Length > DraftLimit || snapshot.Selected < 0 || snapshot.Selected >= snapshot.Drafts.Length ||
                snapshot.Drafts.Any(draft => draft == null || draft.Number < 1 || draft.Number >= Int32.MaxValue - 1 || draft.Text == null) ||
                snapshot.Drafts.Select(draft => draft.Number).Distinct().Count() != snapshot.Drafts.Length) {
                loadFailed = true;
                return;
            }

            foreach (var draft in snapshot.Drafts) AddDraft(false, draft);
            nextDraft = snapshot.Drafts.Max(draft => draft.Number) + 1;
            tabs.SelectedIndex = snapshot.Selected;
        }

        void QueueSave()
        {
            if (restoring) return;
            dirty = true;
            if (loadFailed) return;
            autosave.Stop();
            autosave.Start();
        }

        bool SaveDrafts()
        {
            autosave.Stop();
            if (!dirty) return true;
            if (loadFailed) return false;
            var snapshot = new Snapshot {
                Selected = tabs.SelectedIndex,
                Drafts = tabs.Items.Cast<TabItem>().Select(tab => new Draft {
                    Number = (int)tab.DataContext,
                    Text = ((TextBox)tab.Content).Text
                }).ToArray()
            };
            string json = null;
            try { json = serializer.Serialize(snapshot); }
            catch (InvalidOperationException) { }
            saveFailed = json == null || !Kit.TryWriteScratchpad(baseline, json);
            if (!saveFailed) baseline = json;
            dirty = saveFailed;
            ShowStatus();
            return !saveFailed;
        }

        internal bool ConfirmClose(Window owner)
        {
            if (SaveDrafts()) return true;
            return MessageBox.Show(owner, "Flow couldn’t save the current Scratchpad drafts. Close and discard these changes?",
                "Close Flow", MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) == MessageBoxResult.Yes;
        }

        void CloseDraft()
        {
            var editor = Editor();
            if (editor == null) return;
            if (editor.Text.Length != 0 && MessageBox.Show(Window.GetWindow(this),
                "Delete this draft from Scratchpad?", "Close draft", MessageBoxButton.YesNo,
                MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
            int previous = tabs.SelectedIndex;
            tabs.Items.RemoveAt(previous);
            if (tabs.Items.Count == 0) AddDraft(true);
            else {
                tabs.SelectedIndex = Math.Min(previous, tabs.Items.Count - 1);
                Editor().Focus();
            }
            QueueSave();
            ShowStatus();
        }
    }
}
