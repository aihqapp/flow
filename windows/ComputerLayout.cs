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
        static readonly Brush hud = Kit.Color("#272431");
        static readonly Brush darkSurface = Kit.Color("#23212C");
        static readonly Brush darkField = Kit.Color("#332F3F");
        static readonly Brush darkLine = Kit.Color("#524B61");
        static readonly Brush pale = Kit.Color("#D8D2E5");
        static readonly Brush paleAccent = Kit.Color("#D7C9FF");
        static readonly Brush stopInk = Kit.Color("#9E3339");
        static readonly VisualBrush workspaceHint = ComposerHint(Kit.Muted);
        static readonly VisualBrush floatingHint = ComposerHint(pale);

        readonly Border surface = new Border();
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
            MaxHeight = 72, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
        };
        readonly Border replyCard = new Border();
        StackPanel intro;
        Button headerMark, returnToWorkspace, startFromWorkspace;
        bool compact;

        void BuildPresentation()
        {
            surface.Child = panel;
            surface.Background = Kit.Paper;
            Children.Add(surface);

            var heading = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            title.Margin = new Thickness(0, 0, 8, 1);
            title.Foreground = Kit.Ink;
            heading.Children.Add(title);
            status.Margin = new Thickness(0);
            status.MouseLeftButtonDown += MoveFloating;
            heading.Children.Add(status);

            headerMark = Kit.Btn("Talk or type", ToggleComposer);
            headerMark.Content = WaveformMark(32);
            headerMark.Padding = new Thickness(3);
            AutomationProperties.SetName(headerMark, "Talk or type");
            returnToWorkspace = Kit.Btn("×", delegate { if (floating != null) floating.Close(); });
            returnToWorkspace.FontSize = 19;
            returnToWorkspace.Padding = new Thickness(7, 1, 7, 2);
            returnToWorkspace.ToolTip = "Return to workspace";
            AutomationProperties.SetName(returnToWorkspace, "Return to workspace");
            startFromWorkspace = Kit.Btn("Start on desktop", Float, true);
            var controls = Kit.Row(startFromWorkspace, stop, returnToWorkspace);
            var headerRow = new DockPanel { Children = { headerMark, controls, heading } };
            DockPanel.SetDock(controls, Dock.Right);
            header.Child = headerRow;
            Add(header, Dock.Top);

            toolsOpen.Content = "Task tools";
            toolsOpen.ToolTip = "Show instructions and available controls for this mode";
            toolsOpen.Padding = new Thickness(11, 5, 11, 5);
            toolsOpen.MinHeight = 30;
            toolsOpen.Margin = new Thickness(0, 0, 8, 0);
            toolsOpen.Background = Kit.Rail;
            toolsOpen.Foreground = Kit.Ink;
            toolsOpen.BorderBrush = Kit.Edge;
            toolsOpen.Checked += delegate { UpdatePresentation(); };
            toolsOpen.Unchecked += delegate { UpdatePresentation(); };
            mode.Margin = new Thickness(0, 0, 8, 0);
            mode.MinHeight = 30;
            mode.BorderBrush = Kit.Edge;
            toolsRow.Children.Add(new WrapPanel { Children = { toolsOpen, mode, pin } });
            toolsRow.Margin = new Thickness(20, 10, 20, 0);
            Add(toolsRow, Dock.Top);

            guide.Foreground = Kit.Muted;
            guide.LineHeight = 20;
            guide.Margin = new Thickness(0);
            toolsDetails.Margin = new Thickness(20, 10, 20, 0);
            toolsDetails.Children.Add(guide);
            Add(toolsDetails, Dock.Top);
            BuildDesktopBar();
            desktopBar.Margin = new Thickness(18, 5, 18, 0);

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
            input.TextChanged += delegate { UpdateInputHint(); };
            input.IsKeyboardFocusedChanged += delegate { UpdateInputHint(); };
            submit.MinWidth = 66;
            submit.Margin = new Thickness(8, 0, 0, 0);
            submit.VerticalAlignment = VerticalAlignment.Center;
            DockPanel.SetDock(submit, Dock.Right);
            var entry = new DockPanel { Children = { submit, input } };
            var voiceOptions = new WrapPanel { Children = { speak, handsFree, read } };
            voiceOptions.Margin = new Thickness(0, 5, 0, 0);
            interruptionStatus.Foreground = Kit.Highlight;
            interruptionStatus.Margin = new Thickness(6, 2, 6, 0);
            composer.Child = new StackPanel { Children = { entry, voiceOptions, interruptionStatus } };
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
            requestHistory.Content = request;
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

            var introTitle = Kit.Label("Talk or type to Flow", 28, true);
            introTitle.TextAlignment = TextAlignment.Center;
            introTitle.Foreground = Kit.Ink;
            introCaption.LineHeight = 22;
            introCaption.TextAlignment = TextAlignment.Center;
            introCaption.Foreground = Kit.Muted;
            introCaption.MaxWidth = 425;
            introCaption.Margin = new Thickness(0, 1, 0, 12);
            start.HorizontalAlignment = HorizontalAlignment.Center;
            intro = new StackPanel {
                VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(8),
                Children = { WaveformMark(54), introTitle, introCaption, start }
            };
            var results = new DockPanel { Children = { requestCard, replyCard } };
            panel.Children.Add(new Grid { Margin = new Thickness(20, 12, 20, 4), Children = { results, intro } });
        }

        static VisualBrush ComposerHint(Brush color)
        {
            return new VisualBrush(new TextBlock {
                Text = "Talk or type…", Foreground = color, FontSize = 15,
                FontFamily = new FontFamily("Segoe UI"), Margin = new Thickness(9, 6, 0, 0)
            }) { Stretch = Stretch.None, AlignmentX = AlignmentX.Left, AlignmentY = AlignmentY.Top };
        }

        void UpdateInputHint()
        {
            bool showHint = input.Text.Length == 0 && !input.IsKeyboardFocused;
            input.Background = IsFloating
                ? (showHint ? (Brush)floatingHint : darkField)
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

        void UpdatePresentation()
        {
            if (intro == null) return;
            bool floatingNow = IsFloating;
            bool showTools = toolsOpen.IsChecked == true && !compact;
            bool hasReply = response.Text.Length != 0;
            bool hasRequest = request.Text.Length != 0;
            bool small = floatingNow && compact && stage == Stage.Idle && !hasReply && !hasRequest;
            bool showIntro = !floatingNow && !hasReply && !hasRequest && stage == Stage.Idle;

            surface.Width = floatingNow ? (small ? 290 : 426) : Double.NaN;
            surface.Background = floatingNow ? darkSurface : Kit.Paper;
            surface.CornerRadius = floatingNow ? new CornerRadius(18) : new CornerRadius(0);
            header.Background = floatingNow ? hud : Kit.Paper;
            header.CornerRadius = floatingNow ? new CornerRadius(18, 18, 0, 0) : new CornerRadius(0);
            header.Padding = floatingNow ? new Thickness(7, 5, 7, 5) : new Thickness(17, 9, 17, 9);
            header.BorderBrush = Kit.Edge;
            header.BorderThickness = floatingNow ? new Thickness(0) : new Thickness(0, 0, 0, 1);
            headerMark.Margin = new Thickness(0, 0, 8, 0);
            headerMark.BorderThickness = new Thickness(0);
            headerMark.Background = floatingNow ? hud : Kit.Paper;
            headerMark.ToolTip = floatingNow ? (compact ? "Show composer" : "Collapse composer") : "Focus instruction";
            AutomationProperties.SetHelpText(headerMark, (string)headerMark.ToolTip);
            title.Visibility = floatingNow ? Visibility.Collapsed : Visibility.Visible;
            status.Foreground = floatingNow ? Brushes.White : Kit.Muted;
            status.FontSize = 13;
            returnToWorkspace.Visibility = floatingNow ? Visibility.Visible : Visibility.Collapsed;
            startFromWorkspace.Visibility = !floatingNow && !showIntro ? Visibility.Visible : Visibility.Collapsed;
            stop.Foreground = stopInk;
            stop.ToolTip = "Stop Computer Use";

            toolsRow.Visibility = compact ? Visibility.Collapsed : Visibility.Visible;
            toolsDetails.Visibility = showTools ? Visibility.Visible : Visibility.Collapsed;
            pin.Visibility = floatingNow ? Visibility.Visible : Visibility.Collapsed;
            pin.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            handsFree.Foreground = read.Foreground = floatingNow ? Brushes.White : Kit.Ink;
            desktopBar.Visibility = Apps && showTools ? Visibility.Visible : Visibility.Collapsed;
            shortcut.Visibility = !floatingNow || showTools ? Visibility.Visible : Visibility.Collapsed;
            shortcut.Foreground = guide.Foreground = floatingNow ? pale : Kit.Muted;
            interruptionStatus.Foreground = floatingNow ? paleAccent : Kit.Highlight;
            composer.Visibility = compact ? Visibility.Collapsed : Visibility.Visible;
            composer.Margin = new Thickness(floatingNow ? 12 : 20, 0, floatingNow ? 12 : 20, floatingNow ? 12 : 0);
            composer.Background = floatingNow ? hud : Kit.Rail;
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
            introCaption.Text = Apps
                ? "Use your mic or type to work across Windows apps."
                : Native ? "Use your mic or type to run reviewed button commands."
                : "Use your mic or type to work in a temporary browser. Review each action before it runs.";
        }
    }
}
