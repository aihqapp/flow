using System;
using System.Linq;
using System.Speech.Synthesis;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace Flow
{
    public sealed partial class AskPane
    {
        Button providerButton;
        Popup conversationsPopup;

        static FrameworkElement AskWaveform()
        {
            var bars = new Canvas { Width = 280, Height = 68, Margin = new Thickness(0, 0, 0, 14),
                IsHitTestVisible = false };
            var random = new Random(36);
            for (int index = 0; index < 65; index++) {
                double position = index / 64.0;
                double envelope = Math.Pow(Math.Sin(position * Math.PI), 2.5);
                double height = 2 + envelope * (12 + 48 * random.NextDouble());
                var bar = new Border { Width = 2.5, Height = height, CornerRadius = new CornerRadius(1.2),
                    Opacity = .3 + .7 * envelope, Background = new SolidColorBrush(Color.FromRgb(
                        (byte)(50 + 155 * position), (byte)(125 - 60 * Math.Sin(position * Math.PI)), 238)) };
                Canvas.SetLeft(bar, index * 4.3);
                Canvas.SetTop(bar, (68 - height) / 2);
                bars.Children.Add(bar);
            }
            return bars;
        }

        Button ConversationButton()
        {
            var button = Kit.Btn("Conversations", delegate { conversationsPopup.IsOpen = !conversationsPopup.IsOpen; });
            button.Foreground = Kit.Highlight;
            button.BorderBrush = Brushes.Transparent;
            var search = Kit.Field("Search conversations");
            var rows = new StackPanel();
            var panel = new StackPanel { Width = 340 };
            var start = Kit.Btn("New", delegate { conversationsPopup.IsOpen = false; NewChat(); });
            var refresh = Kit.Btn("⟳", delegate { conversationsPopup.IsOpen = false; Open(); });
            AutomationProperties.SetName(refresh, "Refresh conversations");
            refresh.ToolTip = "Reload saved conversations from this checkout";
            var heading = new DockPanel();
            var actions = Line(refresh, start);
            DockPanel.SetDock(actions, Dock.Right);
            heading.Children.Add(actions);
            heading.Children.Add(Kit.Label("Conversations", 16, true));
            panel.Children.Add(heading);
            panel.Children.Add(search);
            panel.Children.Add(new ScrollViewer { Content = rows, MaxHeight = 275,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
            Action fill = delegate {
                rows.Children.Clear();
                foreach (ComboBoxItem item in chats.Items) {
                    if (!(item.DataContext is string)) continue;
                    string subtitle = (string)item.Content;
                    string title = item.ToolTip as string;
                    if (String.IsNullOrEmpty(title)) title = subtitle;
                    if ((title + " " + subtitle).IndexOf(search.Text, StringComparison.OrdinalIgnoreCase) < 0) continue;
                    var row = Kit.Btn(title, delegate {
                        conversationsPopup.IsOpen = false;
                        chats.SelectedItem = item;
                    });
                    AutomationProperties.SetName(row, title + ", " + subtitle);
                    var detail = new StackPanel();
                    detail.Children.Add(Kit.Label(title, 13, true));
                    var owner = Kit.Label(owners[(string)item.DataContext], 12);
                    owner.Foreground = Kit.Muted;
                    detail.Children.Add(owner);
                    row.Content = detail;
                    row.HorizontalContentAlignment = HorizontalAlignment.Left;
                    rows.Children.Add(row);
                }
                if (rows.Children.Count == 0) rows.Children.Add(Kit.Label(search.Text.Length > 0
                    ? "No matching conversations" : "No saved conversations", 12));
            };
            search.TextChanged += delegate { fill(); };
            conversationsPopup = new Popup { PlacementTarget = button, Placement = PlacementMode.Bottom,
                StaysOpen = false, AllowsTransparency = true, Child = new Border {
                    Background = Kit.Rail, BorderBrush = Kit.Edge, BorderThickness = new Thickness(1),
                    CornerRadius = new CornerRadius(12), Padding = new Thickness(10), Child = panel } };
            conversationsPopup.Opened += delegate { start.IsEnabled = newChat.IsEnabled; search.Clear(); fill(); search.Focus(); };
            panel.PreviewKeyDown += delegate(object sender, System.Windows.Input.KeyEventArgs args) {
                if (args.Key != System.Windows.Input.Key.Escape) return;
                args.Handled = true;
                conversationsPopup.IsOpen = false;
                button.Focus();
            };
            return button;
        }

        internal void ProviderPicker()
        {
            if (busy) return;
            if (providers.Items.Count == 0) {
                Providers(null, ShowProviderPicker);
                return;
            }
            ShowProviderPicker();
        }

        void ShowProviderPicker()
        {
            var dialog = AskDialog("Default AI provider", 560);
            var panel = new StackPanel { Margin = new Thickness(18) };
            dialog.Content = panel;
            panel.Children.Add(Kit.Label("Default AI provider", 18, true));
            panel.Children.Add(Kit.Label("Choose a CLI for Ask, Transforms and Computer Use on this PC.", 13));
            var rows = new StackPanel { MinHeight = 244 };
            panel.Children.Add(new Border { Background = Kit.Rail, CornerRadius = new CornerRadius(12),
                Padding = new Thickness(7), Margin = new Thickness(0, 8, 0, 8), Child = rows });
            Action afterClose = null;
            foreach (ComboBoxItem item in providers.Items) {
                string id = (string)item.Tag;
                bool selected = id == provider;
                var row = new DockPanel { Margin = new Thickness(2, 3, 2, 2) };
                var refresh = Kit.Btn("⟳", delegate {
                    afterClose = delegate { Providers(null, null, new { op = "providers", refresh = id }); };
                    dialog.Close();
                });
                refresh.IsEnabled = item.IsEnabled;
                AutomationProperties.SetName(refresh, "Refresh " + item.Content);
                DockPanel.SetDock(refresh, Dock.Right);
                row.Children.Add(refresh);
                if (selected) {
                    var settings = Kit.Btn("Model settings", delegate { afterClose = ModelSettings; dialog.Close(); });
                    DockPanel.SetDock(settings, Dock.Right);
                    row.Children.Add(settings);
                }
                var use = Kit.Btn((selected ? "◉  " : "○  ") + item.Content +
                    (selected ? "    " + Effective(selectedProvider, "model", "defaultModel") : ""), delegate {
                    afterClose = delegate { providers.SelectedItem = item; };
                    dialog.Close();
                });
                use.IsEnabled = item.IsEnabled;
                use.HorizontalContentAlignment = HorizontalAlignment.Left;
                use.BorderBrush = selected ? Kit.Highlight : Kit.Edge;
                row.Children.Add(use);
                rows.Children.Add(row);
            }
            if (true.Equals(Bridge.Get(selectedProvider, "optionsInvalid")))
                panel.Children.Add(Kit.Label("Invalid options. Review model settings.", 13));
            var footer = new DockPanel();
            var done = Kit.Btn("Done", delegate { dialog.Close(); });
            done.IsCancel = true;
            DockPanel.SetDock(done, Dock.Right);
            footer.Children.Add(done);
            footer.Children.Add(Kit.Label("Saved chats keep their original CLI. Images require Codex.", 12));
            panel.Children.Add(footer);
            dialog.ShowDialog();
            if (afterClose != null) afterClose();
        }

        internal void ReplyVoicePicker()
        {
            string[] voices;
            try {
                using (var speech = new SpeechSynthesizer())
                    voices = speech.GetInstalledVoices().Where(voice => voice.Enabled)
                        .Select(voice => voice.VoiceInfo.Name).ToArray();
            } catch (InvalidOperationException) { Kit.ShowError("Windows speech is unavailable."); return; }
            var dialog = AskDialog("Reply voice", 455);
            var panel = new StackPanel { Margin = new Thickness(18) };
            dialog.Content = panel;
            panel.Children.Add(Kit.Label("Reply voice", 19, true));
            panel.Children.Add(Kit.Label("Choose how Flow reads Ask replies aloud on this PC.", 14));
            var picker = Picker(300);
            AutomationProperties.SetName(picker, "Reply voice");
            picker.Items.Add("System default");
            foreach (string voice in voices) picker.Items.Add(voice);
            int saved = Array.IndexOf(voices, Kit.Load("askReplyVoice"));
            picker.SelectedIndex = saved + 1;
            panel.Children.Add(Line(Kit.Label("Voice"), picker));
            panel.Children.Add(Kit.Label("Your choice applies to the next reply.", 13));
            SpeechSynthesizer preview = null;
            Func<string> choice = delegate { return picker.SelectedIndex > 0 ? (string)picker.SelectedItem : ""; };
            var actions = new DockPanel();
            var buttons = Line(Kit.Btn("Cancel", delegate { dialog.Close(); }), Kit.Btn("Done", delegate {
                Kit.Save("askReplyVoice", choice());
                dialog.Close();
            }, true));
            DockPanel.SetDock(buttons, Dock.Right);
            actions.Children.Add(buttons);
            var play = Kit.Btn("▶ Preview", delegate {
                if (preview != null) preview.Dispose();
                try {
                    preview = new SpeechSynthesizer();
                    Voice.SelectInstalledVoice(preview, choice());
                    preview.SpeakAsync("This is how Flow will read your replies.");
                } catch (InvalidOperationException) { Kit.ShowError("Windows speech is unavailable."); }
            });
            actions.Children.Add(Line(play));
            panel.Children.Add(actions);
            dialog.Closed += delegate { if (preview != null) preview.Dispose(); };
            dialog.ShowDialog();
        }

        Window AskDialog(string title, double width)
        {
            // Resolve ownership before constructing a window, since the first Window
            // created in an Application can become MainWindow.
            var owner = Window.GetWindow(this) ?? Application.Current.MainWindow;
            return new Window {
                Title = title, Owner = owner, Width = width,
                SizeToContent = SizeToContent.Height, Background = Kit.Paper, Foreground = Kit.Ink,
                ShowInTaskbar = false, ResizeMode = ResizeMode.NoResize,
                WindowStartupLocation = owner == null ? WindowStartupLocation.CenterScreen : WindowStartupLocation.CenterOwner
            };
        }
    }
}
