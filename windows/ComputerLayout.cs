using System;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace Flow
{
    public sealed partial class ComputerPane
    {
        static readonly Brush hud = Kit.Color("#202020");
        static readonly Brush darkSurface = Kit.Color("#262626");
        static readonly Brush darkField = Kit.Color("#303030");
        static readonly Brush darkLine = Kit.Color("#524B61");
        static readonly Brush pale = Kit.Color("#D8D2E5");
        static readonly Brush paleAccent = Kit.Color("#D7C9FF");
        static readonly Brush stopInk = Kit.Color("#9E3339");
        static readonly VisualBrush workspaceHint = ComposerHint(Kit.Muted);
        static readonly VisualBrush floatingHint = ComposerHint(pale);
        static readonly VisualBrush inlineHint = ComposerHint(Brushes.White, 11);

        readonly Border surface = new Border();
        readonly Grid resultArea = new Grid { Margin = new Thickness(20, 12, 20, 4) };
        readonly Border header = new Border();
        readonly Border composer = new Border();
        readonly ToggleButton toolsOpen = new ToggleButton();
        readonly StackPanel toolsDetails = new StackPanel();
        readonly DockPanel toolsRow = new DockPanel();
        readonly TextBlock title = Kit.Label("Computer Use", 16, true);
        readonly TextBlock request = Kit.Label("", 14);
        readonly TextBlock introCaption = Kit.Label("", 14);
        readonly TextBlock replyLabel = Kit.Label("Flow", 13, true);
        readonly Border requestCard = new Border();
        readonly ScrollViewer requestHistory = new ScrollViewer {
            MaxHeight = 98, Focusable = true, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
        };
        readonly Border replyCard = new Border();
        StackPanel intro;
        Border activeWorkspace;
        TextBlock introTitle;
        Button editorToggle, clearDraft, compactVoice, inlineMic;
        DockPanel headerRow;
        StackPanel heading, composerColumn;
        bool inlineComposer;
        readonly Border stopSquare = new Border {
            Width = 26, Height = 26, CornerRadius = new CornerRadius(13), Background = Brushes.White,
            Child = new Border {
                Width = 10, Height = 10, CornerRadius = new CornerRadius(2), Background = Brushes.Black
            }
        };
        bool editor;
        Point markPress;
        Button headerMark, returnToWorkspace, startFromWorkspace;
        bool compact;

        void BuildPresentation()
        {
            surface.Child = panel;
            surface.Background = Kit.Paper;
            Children.Add(surface);

            heading = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            title.Margin = new Thickness(0, 0, 8, 1);
            title.Foreground = Kit.Ink;
            heading.Children.Add(toolsOpen);
            heading.Children.Add(title);
            status.Margin = new Thickness(0);
            status.MouseLeftButtonDown += MoveFloating;
            var compactVoiceContent = new System.Windows.Data.Binding("Content") { Source = speak };
            compactVoiceContent.Mode = System.Windows.Data.BindingMode.OneWay;
            heading.Children.Add(status);

            headerMark = Kit.Btn("Talk or type", ToggleComposer);
            headerMark.Content = WaveformMark(32);
            headerMark.Padding = new Thickness(3);
            headerMark.PreviewMouseLeftButtonDown += delegate(object sender, MouseButtonEventArgs e) {
                markPress = e.GetPosition(header);
            };
            headerMark.PreviewMouseMove += delegate(object sender, MouseEventArgs e) {
                if (!IsFloating || e.LeftButton != MouseButtonState.Pressed || !headerMark.IsMouseCaptured) return;
                Vector delta = e.GetPosition(header) - markPress;
                if (Math.Abs(delta.X) < SystemParameters.MinimumHorizontalDragDistance &&
                    Math.Abs(delta.Y) < SystemParameters.MinimumVerticalDragDistance) return;
                headerMark.ReleaseMouseCapture();
                e.Handled = true;
                floating.DragMove();
            };
            AutomationProperties.SetName(headerMark, "Talk or type");
            returnToWorkspace = Kit.Btn("×", delegate { if (floating != null) floating.Close(); });
            returnToWorkspace.FontSize = 19;
            returnToWorkspace.Padding = new Thickness(7, 1, 7, 2);
            returnToWorkspace.ToolTip = "Return to workspace";
            AutomationProperties.SetName(returnToWorkspace, "Return to workspace");
            startFromWorkspace = Kit.Btn("Start on desktop", Float, true);
            editorToggle = Kit.Btn("Task editor", delegate {
                editor = !editor;
                UpdatePresentation();
                if (editor) input.Focus();
            });
            compactVoice = Kit.Btn("Talk", delegate {
                if (CanInterrupt()) InterruptWorkflow();
                else Talk(false);
            });
            compactVoice.SetBinding(ContentControl.ContentProperty, compactVoiceContent);
            compactVoice.SetBinding(IsEnabledProperty, new System.Windows.Data.Binding("IsEnabled") { Source = speak });
            inlineMic = Kit.Btn("Talk", () => Talk(false));
            inlineMic.Content = "\uE720";
            inlineMic.FontFamily = new FontFamily("Segoe MDL2 Assets");
            inlineMic.FontSize = 17;
            inlineMic.Foreground = Brushes.White;
            inlineMic.Background = hud;
            inlineMic.BorderThickness = new Thickness(0);
            inlineMic.Padding = new Thickness(5);
            inlineMic.ToolTip = "Talk";
            AutomationProperties.SetName(inlineMic, "Talk");
            var controls = Kit.Row(editorToggle, startFromWorkspace, compactVoice, inlineMic, stop, returnToWorkspace);
            headerRow = new DockPanel { Children = { headerMark, controls, heading } };
            DockPanel.SetDock(controls, Dock.Right);
            header.Child = headerRow;
            Add(header, Dock.Top);

            toolsOpen.Content = "Task tools";
            toolsOpen.ToolTip = "Show instructions and available controls for this mode";
            toolsOpen.Padding = new Thickness(11, 5, 11, 5);
            toolsOpen.MinHeight = 30;
            toolsOpen.Margin = new Thickness(0, 0, 8, 2);
            toolsOpen.HorizontalAlignment = HorizontalAlignment.Left;
            toolsOpen.Background = Kit.Rail;
            toolsOpen.Foreground = Kit.Ink;
            toolsOpen.BorderBrush = Kit.Edge;
            toolsOpen.Checked += delegate { UpdatePresentation(); };
            toolsOpen.Unchecked += delegate { UpdatePresentation(); };
            mode.Margin = new Thickness(0, 0, 8, 0);
            mode.MinHeight = 30;
            mode.BorderBrush = Kit.Edge;
            var history=Kit.Btn("Task history",()=>new TaskHistory(Window.GetWindow(this)).ShowDialog());
            history.SetBinding(IsEnabledProperty, new System.Windows.Data.Binding("IsEnabled") { Source = mode });
            toolsRow.Children.Add(new WrapPanel { Children = { mode, pin, history } });
            toolsRow.Margin = new Thickness(20, 10, 20, 0);

            guide.Foreground = Kit.Muted;
            guide.LineHeight = 20;
            guide.Margin = new Thickness(0);
            toolsDetails.Margin = new Thickness(20, 10, 20, 0);
            toolsDetails.Children.Add(guide);
            BuildDesktopBar();
            panel.Children.Remove(desktopBar);
            desktopBar.Margin = new Thickness(0, 5, 0, 0);
            toolsRow.Margin = new Thickness(0, 0, 0, 7);
            toolsDetails.Children.Insert(0, toolsRow);
            toolsDetails.Children.Add(desktopBar);
            var controlsPicker = Kit.Btn("Choose control", InspectForPicker);
            controlsPicker.HorizontalAlignment = HorizontalAlignment.Left;
            controlsPicker.Margin = new Thickness(0, 7, 0, 0);
            controlsPicker.SetBinding(IsEnabledProperty, new System.Windows.Data.Binding("IsEnabled") { Source = desktopBar });
            controlsPicker.SetBinding(VisibilityProperty, new System.Windows.Data.Binding("Visibility") { Source = desktopBar });
            toolsDetails.Children.Add(controlsPicker);
            var practice = Kit.Btn("Flow Practice", OpenPractice);
            practice.HorizontalAlignment = HorizontalAlignment.Left;
            practice.Margin = new Thickness(0, 7, 0, 0);
            practice.SetBinding(IsEnabledProperty, new System.Windows.Data.Binding("IsEnabled") { Source = mode });
            toolsDetails.Children.Add(practice);
            var toolsScroll = new ScrollViewer {
                Content = toolsDetails, MaxHeight = 180,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
            };
            var visibility = new System.Windows.Data.Binding("Visibility") { Source = toolsDetails };
            toolsScroll.SetBinding(VisibilityProperty, visibility);
            Add(toolsScroll, Dock.Top);

            shortcut.Foreground = Kit.Muted;
            shortcut.FontSize = 12;
            shortcut.FontWeight = FontWeights.Normal;
            shortcut.Margin = new Thickness(20, 6, 20, 10);
            Add(shortcut, Dock.Bottom);

            input.MinHeight = 48;
            input.MaxHeight = 86;
            input.Margin = new Thickness(0);
            input.FontSize = 15;
            input.Padding = new Thickness(9, 6, 9, 6);
            input.BorderThickness = new Thickness(0);
            AutomationProperties.SetName(input, "Computer instruction");
            input.TextChanged += delegate { UpdatePresentation(); };
            input.IsKeyboardFocusedChanged += delegate { UpdateInputHint(); };
            submit.MinWidth = 66;
            submit.Margin = new Thickness(8, 0, 0, 0);
            submit.VerticalAlignment = VerticalAlignment.Center;
            DockPanel.SetDock(submit, Dock.Right);
            clearDraft = Kit.Btn("Clear", delegate { input.Clear(); input.Focus(); });
            var voiceOptions = new WrapPanel { Children = { speak, clearDraft, handsFree, read } };
            var entry = new DockPanel { Children = { submit, voiceOptions } };
            voiceOptions.Margin = new Thickness(0, 5, 0, 0);
            interruptionStatus.Foreground = Kit.Highlight;
            interruptionStatus.Margin = new Thickness(6, 2, 6, 0);
            composerColumn = new StackPanel { Children = { input, entry, interruptionStatus } };
            composer.Child = composerColumn;
            composer.Background = Kit.Rail;
            composer.BorderBrush = Kit.Edge;
            composer.BorderThickness = new Thickness(1);
            composer.CornerRadius = new CornerRadius(14);
            composer.Padding = new Thickness(9);
            Add(composer, Dock.Bottom);

            decisions.Margin = new Thickness(18, 4, 18, 8);
            Add(decisions, Dock.Bottom);

            request.Margin = new Thickness(0);
            // Keep the full request in this visual tree. A tooltip popup can
            // outlive its HWND when the conversation moves between windows.
            request.TextWrapping = TextWrapping.Wrap;
            requestCard.Background = Kit.Selected;
            requestCard.CornerRadius = new CornerRadius(14);
            requestCard.Padding = new Thickness(14, 9, 14, 9);
            requestCard.Margin = new Thickness(34, 0, 0, 10);
            requestCard.HorizontalAlignment = HorizontalAlignment.Right;
            requestCard.MaxWidth = 560;
            requestCard.ClipToBounds = true;
            requestHistory.Content = request;
            requestHistory.PreviewMouseWheel += delegate(object sender, MouseWheelEventArgs e) {
                if (requestHistory.ScrollableHeight <= 0) return;
                if (e.Delta > 0) requestHistory.LineUp();
                else requestHistory.LineDown();
                e.Handled = true;
            };
            AutomationProperties.SetName(requestHistory, "Submitted instruction");
            requestCard.Child = requestHistory;
            DockPanel.SetDock(requestCard, Dock.Top);

            replyLabel.Foreground = Kit.Highlight;
            replyLabel.Margin = new Thickness(0, 0, 0, 8);
            DockPanel.SetDock(replyLabel, Dock.Top);
            response.Foreground = Kit.Ink;
            response.Background = Brushes.Transparent;
            AutomationProperties.SetName(response, "Computer Use results and action review");
            replyCard.Child = new DockPanel { Children = { replyLabel, response } };
            replyCard.CornerRadius = new CornerRadius(14);
            replyCard.BorderBrush = Kit.Edge;
            response.TextChanged += delegate { UpdatePresentation(); };

            introTitle = Kit.Label("Talk or type to Flow", 28, true);
            introTitle.Margin = new Thickness(0, 18, 0, 12);
            introTitle.TextAlignment = TextAlignment.Center;
            introTitle.Foreground = Kit.Ink;
            introCaption.LineHeight = 22;
            introCaption.TextAlignment = TextAlignment.Center;
            introCaption.Foreground = Kit.Muted;
            introCaption.MaxWidth = 425;
            introCaption.Margin = new Thickness(0, 0, 0, 16);
            start.HorizontalAlignment = HorizontalAlignment.Center;
            start.MinHeight = 36;
            start.Padding = new Thickness(15, 7, 15, 7);
            intro = new StackPanel {
                VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(8),
                Children = { WaveformMark(54), introTitle, introCaption, start }
            };
            var activeTitle = Kit.Label("Flow is on your desktop", 28, true);
            activeTitle.TextAlignment = TextAlignment.Center;
            activeTitle.Margin = new Thickness(0, 18, 0, 12);
            var activeCaption = Kit.Label("Keep this pane open while you work. Click the floating mark to type, or the stop square to stop the task.", 14);
            activeCaption.Foreground = Kit.Muted;
            activeCaption.TextAlignment = TextAlignment.Center;
            activeCaption.MaxWidth = 425;
            activeCaption.Margin = new Thickness(0, 0, 0, 16);
            var activeActions = Kit.Row(Kit.Btn("Stop", Stop), Kit.Btn("Show on desktop", Float, true));
            activeActions.HorizontalAlignment = HorizontalAlignment.Center;
            var activeHeading = Kit.Label("Computer Use", 13);
            activeHeading.Foreground = Kit.Muted;
            activeHeading.Margin = new Thickness(20, 19, 20, 19);
            var activeHeader = new Border {
                BorderBrush = Kit.Edge, BorderThickness = new Thickness(0, 0, 0, 1), Child = activeHeading
            };
            DockPanel.SetDock(activeHeader, Dock.Top);
            activeWorkspace = new Border { Background = Kit.Paper, Child = new DockPanel {
                Children = { activeHeader, new StackPanel {
                    VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(20),
                    Children = { WaveformMark(54), activeTitle, activeCaption, activeActions }
                } }
            } };
            var results = new DockPanel { Children = { requestCard, replyCard } };
            resultArea.Children.Add(results);
            resultArea.Children.Add(intro);
            panel.Children.Add(resultArea);
            System.ComponentModel.DependencyPropertyDescriptor.FromProperty(TextBlock.TextProperty, typeof(TextBlock))
                .AddValueChanged(status, delegate { UpdatePresentation(); });
        }

        static VisualBrush ComposerHint(Brush color, double top = 6)
        {
            return new VisualBrush(new TextBlock {
                Text = "Talk or type…", Foreground = color, FontSize = 15,
                FontFamily = new FontFamily("Segoe UI"), Margin = new Thickness(9, top, 0, 0)
            }) { Stretch = Stretch.None, AlignmentX = AlignmentX.Left, AlignmentY = AlignmentY.Top };
        }

        void UpdateInputHint()
        {
            bool showHint = input.Text.Length == 0 && !input.IsKeyboardFocused;
            input.Background = IsFloating
                ? (showHint ? (inlineComposer ? inlineHint : floatingHint) : (inlineComposer ? hud : darkField))
                : (showHint ? (Brush)workspaceHint : Kit.Paper);
        }

        static Border WaveformMark(double size)
        {
            var bars = new StackPanel {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center
            };
            foreach (double height in new[] { 0.23, 0.43, 0.30, 0.37 }) {
                bars.Children.Add(new Border {
                    Width = size * 0.07, Height = size * height, CornerRadius = new CornerRadius(2),
                    Background = Brushes.White, Margin = new Thickness(size * 0.027, 0, size * 0.027, 0)
                });
            }
            return new Border {
                Child = bars, Width = size, Height = size, CornerRadius = new CornerRadius(size / 2),
                HorizontalAlignment = HorizontalAlignment.Center,
                Background = new RadialGradientBrush(Color.FromRgb(190, 155, 246), Color.FromRgb(102, 84, 200)) {
                    GradientOrigin = new Point(0.3, 0.15), Center = new Point(0.35, 0.26), RadiusX = 0.73, RadiusY = 0.76
                }
            };
        }

        void ShowRequest(string text)
        {
            request.Text = text;
            requestHistory.ScrollToTop();
            UpdatePresentation();
        }

        void ClearRequest()
        {
            request.Text = "";
            requestHistory.ScrollToTop();
        }

        void ToggleComposer()
        {
            if (!IsFloating) { input.Focus(); return; }
            if (inlineComposer) {
                toolsOpen.IsChecked = true;
                input.Focus();
                return;
            }
            if (toolsOpen.IsChecked == true && stage == Stage.Idle && input.Text.Length == 0) {
                toolsOpen.IsChecked = false;
                return;
            }
            compact = !compact;
            UpdatePresentation();
            if (!compact) input.Focus();
        }

        void MoveFloating(object sender, MouseButtonEventArgs e)
        {
            if (!IsFloating) return;
            if (e.ClickCount == 2) ToggleComposer();
            else floating.DragMove();
        }

        void PlaceComposerInput(bool inline)
        {
            if (inlineComposer == inline) return;
            bool restoreFocus = input.IsKeyboardFocused;
            inlineComposer = inline;
            if (inline) {
                composerColumn.Children.Remove(input);
                input.MinHeight = 30;
                input.MaxHeight = 30;
                input.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
                input.VerticalAlignment = VerticalAlignment.Center;
                headerRow.Children.Add(input);
            } else {
                headerRow.Children.Remove(input);
                input.MaxHeight = 86;
                input.MinHeight = 48;
                input.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
                input.VerticalAlignment = VerticalAlignment.Stretch;
                composerColumn.Children.Insert(0, input);
            }
            if (restoreFocus) input.Focus();
        }

        void UpdatePresentation()
        {
            if (intro == null) return;
            bool floatingNow = IsFloating;
            bool showTools = toolsOpen.IsChecked == true && (!floatingNow || !compact);
            bool hasReply = response.Text.Length != 0;
            bool hasRequest = request.Text.Length != 0;
            bool listeningCompact = recording != null && handsFree.IsChecked != true &&
                stage == Stage.Idle && !hasReply && !hasRequest;
            bool small = floatingNow && (listeningCompact ||
                (compact && stage == Stage.Idle && !hasReply && !hasRequest));
            bool inline = floatingNow && !small && !showTools && stage == Stage.Idle && !hasReply && !hasRequest &&
                recording == null && input.Text.Length == 0 && interruptionStatus.Text.Length == 0 &&
                (status.Text == "Ready for a reviewed task" || status.Text == "Ready");
            PlaceComposerInput(inline);
            bool launcher = !floatingNow && !editor && !hasReply && !hasRequest && stage == Stage.Idle;
            bool showIntro = !floatingNow && !hasReply && !hasRequest && stage == Stage.Idle;

            resultArea.Visibility = small || inline ? Visibility.Collapsed : Visibility.Visible;
            decisions.Visibility = inline ? Visibility.Collapsed : Visibility.Visible;
            heading.Visibility = inline ? Visibility.Collapsed : Visibility.Visible;
            surface.Width = floatingNow ? (small ? 326 : 380) : Double.NaN;
            surface.Background = floatingNow ? (small || inline ? hud : darkSurface) : Kit.Paper;
            surface.CornerRadius = floatingNow ? new CornerRadius(inline ? 26 : 18) : new CornerRadius(0);
            header.Background = floatingNow ? hud : Kit.Paper;
            header.CornerRadius = floatingNow ? (small || inline ? new CornerRadius(26) : new CornerRadius(18, 18, 0, 0)) : new CornerRadius(0);
            header.Padding = floatingNow ? new Thickness(7, 5, 7, 5) : new Thickness(17, 9, 17, 9);
            header.BorderBrush = Kit.Edge;
            header.BorderThickness = floatingNow ? new Thickness(0) : new Thickness(0, 0, 0, 1);
            headerMark.Margin = new Thickness(0, 0, 8, 0);
            headerMark.BorderThickness = new Thickness(0);
            headerMark.Background = floatingNow ? hud : Kit.Paper;
            headerMark.ToolTip = floatingNow ? (inline ? "Show composer and task tools" : compact ? "Show composer" : "Toggle composer") : "Focus instruction";
            AutomationProperties.SetHelpText(headerMark, (string)headerMark.ToolTip);
            title.Visibility = floatingNow ? Visibility.Collapsed : Visibility.Visible;
            title.Foreground = Kit.Muted;
            headerMark.Visibility = floatingNow ? Visibility.Visible : Visibility.Collapsed;
            inlineMic.Visibility = inline ? Visibility.Visible : Visibility.Collapsed;
            compactVoice.Visibility = floatingNow && (compact || listeningCompact) ? Visibility.Visible : Visibility.Collapsed;
            toolsOpen.Visibility = small ? Visibility.Collapsed : Visibility.Visible;
            toolsOpen.Foreground = floatingNow ? Brushes.White : Kit.Muted;
            toolsOpen.Background = floatingNow ? hud : Kit.Paper;
            toolsOpen.BorderBrush = floatingNow ? darkLine : Kit.Edge;
            status.Visibility = launcher ? Visibility.Collapsed : Visibility.Visible;
            editorToggle.Visibility = floatingNow ? Visibility.Collapsed : Visibility.Visible;
            editorToggle.Content = editor ? "Desktop launcher" : "Task editor";
            status.Foreground = floatingNow ? Brushes.White : Kit.Muted;
            status.FontSize = 13;
            returnToWorkspace.Visibility = floatingNow && !inline ? Visibility.Visible : Visibility.Collapsed;
            startFromWorkspace.Visibility = !floatingNow && !launcher ? Visibility.Visible : Visibility.Collapsed;
            stop.Visibility = launcher ? Visibility.Collapsed : Visibility.Visible;
            stop.Content = floatingNow ? (object)stopSquare : "Stop";
            stop.Background = floatingNow ? hud : Kit.Paper;
            stop.BorderThickness = floatingNow ? new Thickness(0) : new Thickness(1);
            stop.Padding = floatingNow ? new Thickness(3) : new Thickness(13, 6, 13, 6);
            AutomationProperties.SetName(stop, "Stop");
            stop.Foreground = stopInk;
            stop.ToolTip = "Stop Computer Use";

            toolsRow.Visibility = showTools ? Visibility.Visible : Visibility.Collapsed;
            toolsDetails.Visibility = showTools && !small ? Visibility.Visible : Visibility.Collapsed;
            pin.Visibility = floatingNow ? Visibility.Visible : Visibility.Collapsed;
            pin.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            handsFree.Foreground = read.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            desktopBar.Visibility = Apps && showTools ? Visibility.Visible : Visibility.Collapsed;
            shortcut.Visibility = (!floatingNow && !launcher) || (showTools && !small) ? Visibility.Visible : Visibility.Collapsed;
            shortcut.Foreground = guide.Foreground = floatingNow ? pale : Kit.Muted;
            interruptionStatus.Foreground = floatingNow ? paleAccent : Kit.Highlight;
            composer.Visibility = launcher || inline || (floatingNow && (compact || listeningCompact)) ? Visibility.Collapsed : Visibility.Visible;
            clearDraft.Visibility = floatingNow ? Visibility.Collapsed : Visibility.Visible;
            composer.Margin = floatingNow ? new Thickness(12, 0, 12, 12) : new Thickness(27, 0, 27, 0);
            composer.Background = floatingNow ? hud : Kit.Paper;
            composer.BorderBrush = floatingNow ? darkLine : Kit.Edge;
            input.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            input.CaretBrush = input.Foreground;
            UpdateInputHint();

            requestCard.Visibility = hasRequest ? Visibility.Visible : Visibility.Collapsed;
            request.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            requestCard.Background = floatingNow ? darkField : Kit.Selected;
            replyLabel.Visibility = hasReply ? Visibility.Visible : Visibility.Collapsed;
            replyLabel.Foreground = floatingNow ? paleAccent : Kit.Highlight;
            replyCard.Padding = hasReply ? new Thickness(14, 12, 14, 12) : new Thickness(0);
            replyCard.Background = floatingNow && hasReply ? hud : Brushes.Transparent;
            replyCard.BorderBrush = floatingNow ? darkLine : Kit.Edge;
            replyCard.BorderThickness = hasReply ? new Thickness(1) : new Thickness(0);
            response.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            response.IsTabStop = hasReply;
            response.MaxHeight = floatingNow ? 207 : Double.PositiveInfinity;
            intro.Visibility = showIntro ? Visibility.Visible : Visibility.Collapsed;
            introTitle.Text = launcher ? "Talk or type to Flow" : "Check your draft";
            start.Visibility = launcher ? Visibility.Visible : Visibility.Collapsed;
            introCaption.Text = !launcher ? "Enter instructions below, then choose Send or press Enter." : Apps
                ? "Use your mic or type to work across Windows apps."
                : Native ? "Use your mic or type to run reviewed button commands."
                : "Use your mic or type to work in a temporary browser. Review each action before it runs.";
        }
    }
}
