using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;

namespace Flow
{
    internal sealed class ScratchpadPane : UserControl
    {
        const int DraftLimit = 5;
        readonly TabControl tabs = new TabControl();
        readonly TextBlock status = Kit.Label("Keep up to five drafts until you close this window.", 12);
        readonly Button add, copy, clear, close;
        int nextDraft = 1;

        internal ScratchpadPane()
        {
            var layout = new DockPanel { Margin = new Thickness(28,20,28,20), Background = Kit.Paper };
            Content = layout;
            var heading = new DockPanel { Margin = new Thickness(0,0,0,12) };
            add = Kit.Btn("New draft", delegate { AddDraft(true); });
            add.ToolTip = "Open another draft (Ctrl + N)";
            DockPanel.SetDock(add, Dock.Right);
            heading.Children.Add(add);
            heading.Children.Add(Kit.Label("Scratchpad", 26, true));
            DockPanel.SetDock(heading, Dock.Top);
            layout.Children.Add(heading);

            var footer = new StackPanel { Margin = new Thickness(0,8,0,0) };
            var actions = new WrapPanel();
            copy = Kit.Btn("Copy", CopyDraft, true);
            clear = Kit.Btn("Clear", ClearDraft);
            close = Kit.Btn("Close draft", CloseDraft);
            actions.Children.Add(copy);
            actions.Children.Add(clear);
            actions.Children.Add(close);
            footer.Children.Add(actions);
            footer.Children.Add(status);
            DockPanel.SetDock(footer, Dock.Bottom);
            layout.Children.Add(footer);

            AutomationProperties.SetName(tabs, "Scratchpad drafts");
            tabs.Background = Kit.Paper;
            tabs.SelectionChanged += delegate { ShowStatus(); };
            layout.Children.Add(tabs);
            PreviewKeyDown += delegate(object sender, KeyEventArgs e) {
                if (e.Key != Key.N || Keyboard.Modifiers != ModifierKeys.Control || !add.IsEnabled) return;
                e.Handled = true;
                AddDraft(true);
            };
            AddDraft(false);
        }

        TextBox Editor()
        {
            var tab = tabs.SelectedItem as TabItem;
            return tab == null ? null : tab.Content as TextBox;
        }

        void AddDraft(bool focus)
        {
            if (tabs.Items.Count >= DraftLimit) return;
            string label = "Draft " + nextDraft++;
            var header = Kit.Label(label, 13);
            header.MaxWidth = 132;
            header.TextWrapping = TextWrapping.NoWrap;
            header.TextTrimming = TextTrimming.CharacterEllipsis;
            var editor = Kit.Field("Type or dictate…", true);
            editor.Margin = new Thickness(0);
            editor.Padding = new Thickness(13,10,13,10);
            editor.BorderThickness = new Thickness(0);
            editor.FontSize = 15;
            editor.AcceptsReturn = true;
            AutomationProperties.SetName(editor, "Scratchpad draft");
            var tab = new TabItem { Header = header, Content = editor };
            AutomationProperties.SetName(tab, label);
            editor.TextChanged += delegate {
                string text = editor.Text.Trim();
                int end = text.IndexOfAny(new[] { '\r','\n' });
                header.Text = text.Length == 0 ? label : end < 0 ? text : text.Substring(0,end);
                ShowStatus();
            };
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
            clear.IsEnabled = hasText;
            close.IsEnabled = editor != null;
            status.Text = message ?? "Keep up to five drafts until you close this window.";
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

        internal bool ConfirmClose(Window owner)
        {
            foreach (TabItem tab in tabs.Items) {
                var editor = tab.Content as TextBox;
                if (editor != null && editor.Text.Length != 0)
                    return MessageBox.Show(owner, "Closing this window will discard your Scratchpad drafts. Close anyway?",
                        "Close Flow", MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) == MessageBoxResult.Yes;
            }
            return true;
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
            ShowStatus();
        }
    }
}
