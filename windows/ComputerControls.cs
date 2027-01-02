using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;

namespace Flow
{
    public sealed partial class ComputerPane
    {
        sealed class ControlChoice
        {
            internal readonly string Label, Kind;
            internal readonly bool CanClick;

            internal ControlChoice(string label, string kind, bool canClick)
            {
                Label = label;
                Kind = kind;
                CanClick = canClick;
            }
        }

        Window controlPicker;
        DesktopWindow draftWindow;
        ControlChoice draftControl;

        void InspectForPicker()
        {
            if (!Apps || !VisibleSession() || stage != Stage.Idle || recording != null) return;
            var window = windows.SelectedItem as DesktopWindow;
            if (window == null) { DesktopEnd("Add a window first."); return; }
            Silence();
            ReviewDesktop("Switch to " + window.Description + " and inspect its controls locally?", "Switch and inspect",
                () => OnWindow(window, active => {
                    var controls = NativeControls.List(window.Handle, active);
                    return controls.Select(control => new ControlChoice(control.Label, control.Kind,
                        control.Kind == "Button" && controls.Count(other => !other.Editable &&
                        String.Equals(other.Label, control.Label, StringComparison.OrdinalIgnoreCase)) == 1)).ToArray();
                }, controls => {
                    DesktopEnd("Local inspection");
                    response.Clear();
                    OpenControlPicker(window, controls);
                }));
        }

        void OpenControlPicker(DesktopWindow window, ControlChoice[] controls)
        {
            int stamp = generation;
            var owner = Window.GetWindow(panel);
            if (owner == null) return;
            var dialog = new Window {
                Title = "Controls in this window", Owner = owner, WindowStartupLocation = WindowStartupLocation.CenterOwner,
                Width = 510, Height = 456, MaxHeight = SystemParameters.WorkArea.Height,
                ShowInTaskbar = false, Background = Kit.Paper, Foreground = Kit.Ink
            };
            dialog.Content = BuildControlPicker(controls, control => {
                if (stamp != generation || !VisibleSession() || stage != Stage.Idle ||
                    !ReferenceEquals(window, windows.SelectedItem)) { dialog.Close(); return; }
                editor = true;
                compact = false;
                input.Text = "Click " + control.Label;
                draftWindow = window;
                draftControl = control;
                status.Text = "Review the draft, then choose Send.";
                UpdatePresentation();
                dialog.Close();
                input.Focus();
            }, dialog.Close);
            controlPicker = dialog;
            try { dialog.ShowDialog(); }
            finally { controlPicker = null; }
        }

        static FrameworkElement BuildControlPicker(ControlChoice[] controls, Action<ControlChoice> select, Action cancel)
        {
            var panel = new DockPanel { Margin = new Thickness(24) };
            var title = Kit.Label("Controls in this window", 20, true);
            title.Margin = new Thickness(0, 0, 0, 10);
            DockPanel.SetDock(title, Dock.Top);
            panel.Children.Add(title);
            var hint = Kit.Label("Choose a button to add a click to your draft. Check the name before approving.");
            hint.Foreground = Kit.Muted;
            hint.Margin = new Thickness(0, 0, 0, 20);
            DockPanel.SetDock(hint, Dock.Top);
            panel.Children.Add(hint);
            var close = Kit.Btn("Cancel", cancel);
            close.IsCancel = true;
            close.HorizontalAlignment = HorizontalAlignment.Right;
            DockPanel.SetDock(close, Dock.Bottom);
            panel.Children.Add(close);

            var rows = new StackPanel();
            if (controls.Length == 0) rows.Children.Add(Kit.Label("No supported controls."));
            for (int i = 0; i < controls.Length; i++) {
                var item = controls[i];
                var kind = Kit.Label(item.Kind, 13);
                kind.Foreground = Kit.Muted;
                DockPanel.SetDock(kind, Dock.Right);
                var number = Kit.Label((i + 1).ToString(), 13);
                number.Foreground = Kit.Highlight;
                number.Width = 24;
                var name = Kit.Label(item.Label);
                var row = new DockPanel { Children = { kind, number, name } };
                if (item.CanClick) {
                    var button = Kit.Btn(item.Label, () => select(item));
                    button.Content = row;
                    button.HorizontalContentAlignment = HorizontalAlignment.Stretch;
                    button.Margin = new Thickness(0);
                    button.BorderThickness = new Thickness(0);
                    button.Padding = new Thickness(10, 3, 10, 3);
                    System.Windows.Automation.AutomationProperties.SetName(button, item.Label);
                    rows.Children.Add(button);
                } else {
                    row.Margin = new Thickness(10, 3, 10, 3);
                    row.MinHeight = 28;
                    rows.Children.Add(row);
                }
                rows.Children.Add(new Border { BorderBrush = Kit.Edge, BorderThickness = new Thickness(0, 0, 0, 1) });
            }
            panel.Children.Add(new ScrollViewer {
                Content = rows, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
            });
            return panel;
        }

        Action TakeControlDraft(string text)
        {
            var control = draftControl;
            var window = draftWindow;
            draftControl = null;
            draftWindow = null;
            if (!Apps || stage != Stage.Idle || control == null || window == null ||
                !String.Equals(text, "Click " + control.Label, StringComparison.Ordinal)) return null;
            return delegate {
                if (!ReferenceEquals(window, windows.SelectedItem)) {
                    DesktopEnd("Selected window changed. Choose the control again.");
                    return;
                }
                lastVerified = null;
                ReviewWrite(window, control.Label, null, "", "Button");
            };
        }
    }
}
