using System;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Media;

namespace Flow
{
    internal sealed class TransformsPane : UserControl
    {
        enum Format { Lowercase, NoPeriod, List, Jira }

        static readonly char[] terminalPunctuation = { '.', ',', ';', ':', '。', '、', '，', '；', '：' };
        readonly TextBox source = Kit.Field("Enter text…", true);
        readonly TextBox preview = Kit.Field("Enter text above to see the result.", true);
        readonly TextBox custom = Kit.Field("Rewrite instructions", true);
        readonly TextBlock detail = Kit.Label("", 13);
        readonly TextBlock feedback = Kit.Label("", 13);
        readonly TextBlock previewHeading = Caption("Local preview");
        readonly Button copy, openAi;
        readonly RadioButton lowercase;
        Format? format = Format.Lowercase;
        string prompt;
        bool customPrompt;

        internal Action ViewHistory { get; set; }
        internal Action OpenProvider { get; set; }

        internal TransformsPane()
        {
            Background = Kit.Paper;
            var heading = Kit.Label("Transforms", 22, true);
            heading.Margin = new Thickness(0, 0, 0, 16);
            heading.Foreground = Kit.Ink;
            var caption = Caption("Type or paste text for a one-time edit.");
            var provider = Kit.Btn("AI provider…", delegate { if (OpenProvider != null) OpenProvider(); });
            provider.Margin = new Thickness(8, 0, 0, 0);
            DockPanel.SetDock(provider, Dock.Right);
            var introduction = new DockPanel {
                Margin = new Thickness(0, 0, 0, 10), Children = { provider, caption }
            };
            source.Height = 87;
            source.Margin = new Thickness(0, 0, 0, 1);
            source.Padding = new Thickness(10, 8, 10, 8);
            source.FontSize = 15;
            source.BorderBrush = Kit.Edge;
            AutomationProperties.SetName(source, "Text to transform");

            var formats = new UniformGrid { Columns = 4 };
            lowercase = FormatCard("Lowercase", "Hello → hello", Format.Lowercase);
            formats.Children.Add(lowercase);
            formats.Children.Add(FormatCard("No final period", "Done. → Done", Format.NoPeriod));
            formats.Children.Add(FormatCard("Make a list", "Bullet each line", Format.List));
            formats.Children.Add(FormatCard("Jira draft", "Format locally", Format.Jira));

            var rewrites = new UniformGrid { Columns = 3 };
            rewrites.Children.Add(RewriteCard("Polish", "Keep your voice",
                "Improve grammar, clarity and flow. Preserve the author's tone, meaning and details."));
            rewrites.Children.Add(RewriteCard("Make concise", "Cut repetition",
                "Remove repetition and unnecessary words. Keep every fact, requirement and request."));
            rewrites.Children.Add(RewriteCard("Simplify", "Use plain language",
                "Use plain language and short sentences. Explain complex phrases without losing precision."));
            rewrites.Children.Add(RewriteCard("Professional", "Use a business tone",
                "Use courteous, direct, professional language. Keep all facts and requests."));
            rewrites.Children.Add(RewriteCard("Write a prompt", "Structure AI instructions",
                "Turn these notes into a clear prompt for an AI assistant. Include the supplied goal, context, constraints and desired output. Keep every requirement. Leave missing details open."));
            rewrites.Children.Add(RewriteCard("Custom prompt", "Use your instructions", null));

            openAi = Kit.Btn("Review AI preview", ShowAiPreview, true);
            openAi.HorizontalAlignment = HorizontalAlignment.Left;
            openAi.Margin = new Thickness(0);
            custom.Height = 66;
            custom.Margin = new Thickness(0, 0, 0, 8);
            detail.Foreground = Kit.Muted;
            detail.Margin = new Thickness(0, 0, 0, 8);

            preview.IsReadOnly = true;
            preview.BorderThickness = new Thickness(0);
            preview.Margin = new Thickness(0, 1, 0, 8);
            preview.MinHeight = 34;
            preview.MaxHeight = 180;
            preview.Padding = new Thickness(0, 6, 0, 6);
            preview.FontSize = 15;
            AutomationProperties.SetName(preview, "Transform result");
            copy = Kit.Btn("Copy result", CopyResult, true);
            copy.Margin = new Thickness(0, 0, 8, 0);
            var clear = Kit.Btn("Clear", Clear);
            clear.Margin = new Thickness(0);
            feedback.Foreground = Kit.Highlight;
            feedback.Margin = new Thickness(10, 0, 0, 0);
            var actions = new WrapPanel { Children = { copy, clear, feedback } };
            var previewCard = new Border {
                Background = Kit.Pair("#FAFAFB", "#1C1C1C"), BorderBrush = Kit.Edge, BorderThickness = new Thickness(1),
                CornerRadius = new CornerRadius(8), Padding = new Thickness(13),
                Margin = new Thickness(0, 12, 0, 0),
                Child = new StackPanel { Children = { previewHeading, preview, actions } }
            };

            var history = Kit.Btn("View recent dictations", delegate { if (ViewHistory != null) ViewHistory(); });
            history.Margin = new Thickness(0, 8, 0, 0);
            var historyActions = new StackPanel {
                Margin = new Thickness(0, 16, 0, 0),
                Children = { Caption("Choose the transform icon beside a recent preview on Home."), history }
            };
            Loaded += delegate {
                historyActions.Visibility = ViewHistory == null ? Visibility.Collapsed : Visibility.Visible;
                provider.Visibility = OpenProvider == null ? Visibility.Collapsed : Visibility.Visible;
            };
            formats.Margin = rewrites.Margin = new Thickness(0, 0, -8, 0);
            var divider = new Border { Height = 1, Background = Kit.Edge, Margin = new Thickness(0, 0, 0, 9) };
            var options = new StackPanel {
                Children = { heading, divider, introduction, source, Section("Quick formats"), formats,
                    Section("Rewrite with AI"), rewrites, detail, custom, openAi, previewCard, historyActions },
                Margin = new Thickness(16, 10, 16, 24)
            };
            options.SizeChanged += delegate {
                formats.Columns = options.ActualWidth < 320 ? 1 : options.ActualWidth < 565 ? 2 : 4;
                rewrites.Columns = options.ActualWidth < 320 ? 1 : options.ActualWidth < 445 ? 2 : 3;
            };
            Content = new ScrollViewer { Content = options, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
            source.TextChanged += delegate { UpdateResult(); };
            custom.TextChanged += delegate { UpdateResult(); };
            lowercase.IsChecked = true;
        }

        static TextBlock Caption(string text)
        {
            var label = Kit.Label(text, 13);
            label.Foreground = Kit.Muted;
            label.Margin = new Thickness(0);
            return label;
        }

        static TextBlock Section(string text)
        {
            var label = Caption(text);
            label.FontWeight = FontWeights.SemiBold;
            label.Margin = new Thickness(0, 9, 0, 7);
            return label;
        }

        RadioButton FormatCard(string title, string subtitle, Format choice)
        {
            return Card(title, subtitle, delegate {
                format = choice;
                prompt = null;
                customPrompt = false;
                UpdateResult();
            });
        }

        RadioButton RewriteCard(string title, string subtitle, string instructions)
        {
            return Card(title, subtitle, delegate {
                format = null;
                prompt = instructions;
                customPrompt = instructions == null;
                UpdateResult();
            });
        }

        static RadioButton Card(string title, string subtitle, Action select)
        {
            var name = Kit.Label(title, 14, true);
            name.Margin = new Thickness(0, 0, 0, 4);
            name.Foreground = Kit.Ink;
            var hint = Caption(subtitle);
            var frame = new FrameworkElementFactory(typeof(Border), "CardFrame");
            frame.SetValue(Border.BackgroundProperty, Kit.Pair("#FAFAFB", "#1C1C1C"));
            frame.SetValue(Border.BorderBrushProperty, Kit.Edge);
            frame.SetValue(Border.BorderThicknessProperty, new Thickness(1));
            frame.SetValue(Border.CornerRadiusProperty, new CornerRadius(8));
            frame.SetValue(Border.PaddingProperty, new Thickness(9, 8, 9, 8));
            var presenter = new FrameworkElementFactory(typeof(ContentPresenter));
            frame.AppendChild(presenter);
            var template = new ControlTemplate(typeof(RadioButton)) { VisualTree = frame };
            var hover = new Trigger { Property = IsMouseOverProperty, Value = true };
            hover.Setters.Add(new Setter(Border.BorderBrushProperty, Kit.Highlight, "CardFrame"));
            template.Triggers.Add(hover);
            var selected = new Trigger { Property = ToggleButton.IsCheckedProperty, Value = true };
            selected.Setters.Add(new Setter(Border.BorderBrushProperty, Kit.Highlight, "CardFrame"));
            selected.Setters.Add(new Setter(Border.BackgroundProperty, Kit.Selected, "CardFrame"));
            template.Triggers.Add(selected);
            var focused = new Trigger { Property = IsKeyboardFocusedProperty, Value = true };
            focused.Setters.Add(new Setter(Border.BorderBrushProperty, Kit.Highlight, "CardFrame"));
            focused.Setters.Add(new Setter(Border.BorderThicknessProperty, new Thickness(2), "CardFrame"));
            template.Triggers.Add(focused);
            var card = new RadioButton {
                Template = template, GroupName = "Transform choice", Margin = new Thickness(0, 0, 8, 6),
                MinHeight = 54
            };
            var checkedIcon = Kit.Label("✓", 13, true);
            checkedIcon.Foreground = Kit.Highlight;
            checkedIcon.Margin = new Thickness(6, 0, 0, 0);
            checkedIcon.VerticalAlignment = VerticalAlignment.Top;
            checkedIcon.SetBinding(VisibilityProperty, new Binding("IsChecked") {
                Source = card, Converter = new BooleanToVisibilityConverter()
            });
            DockPanel.SetDock(checkedIcon, Dock.Right);
            card.Content = new DockPanel {
                Children = { checkedIcon, new StackPanel { Children = { name, hint } } }
            };
            AutomationProperties.SetName(card, title);
            AutomationProperties.SetHelpText(card, subtitle);
            card.Checked += delegate { select(); };
            return card;
        }

        void UpdateResult()
        {
            feedback.Text = "";
            bool ai = !format.HasValue;
            preview.Text = !ai && !String.IsNullOrWhiteSpace(source.Text) ? LocalResult(format.Value, source.Text) : "";
            copy.IsEnabled = !String.IsNullOrWhiteSpace(preview.Text);
            previewHeading.Text = ai ? "AI preview" : "Local preview";
            preview.Visibility = copy.Visibility = ai ? Visibility.Collapsed : Visibility.Visible;
            detail.Text = format == Format.Jira
                ? "The first line is the summary, the second is the description, and the following lines become bullets."
                : ai ? "Review the text, instructions and selected provider before sending." : "";
            detail.Visibility = detail.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
            custom.Visibility = customPrompt ? Visibility.Visible : Visibility.Collapsed;
            openAi.Visibility = ai ? Visibility.Visible : Visibility.Collapsed;
            openAi.IsEnabled = !String.IsNullOrWhiteSpace(source.Text) && (!customPrompt || !String.IsNullOrWhiteSpace(custom.Text));
        }

        static string LocalResult(Format choice, string text)
        {
            if (choice == Format.Lowercase) return text.ToLowerInvariant();
            if (choice == Format.NoPeriod) {
                string body = text.TrimEnd();
                if (body.EndsWith("...", StringComparison.Ordinal)) return text;
                return body.TrimEnd(terminalPunctuation) + text.Substring(body.Length);
            }
            var lines = text.Split(new[] { "\r\n", "\n", "\r" }, StringSplitOptions.None)
                .Select(line => line.Trim()).Where(line => line.Length != 0).ToArray();
            if (choice == Format.List) return String.Join(Environment.NewLine, lines.Select(line => "• " + line));
            if (lines.Length == 0) return "";
            var sections = new[] { "Summary: " + lines[0] };
            if (lines.Length > 1) sections = sections.Concat(new[] { "", "Description:", lines[1] }).ToArray();
            return String.Join(Environment.NewLine, sections.Concat(lines.Skip(2).Select(line => "• " + line)));
        }

        void ShowAiPreview()
        {
            var owner = Window.GetWindow(this);
            if (owner == null || !openAi.IsEnabled) return;
            TransformPreview.Show(owner, customPrompt ? custom.Text : prompt, source.Text);
        }

        void CopyResult()
        {
            if (!copy.IsEnabled) return;
            try {
                Clipboard.SetText(preview.Text);
                feedback.Text = "Copied result";
            } catch (ExternalException) {
                feedback.Text = "Could not access the clipboard. Try again.";
            }
        }

        void Clear()
        {
            ReplaceDraft(source, "");
            ReplaceDraft(custom, "");
            lowercase.IsChecked = true;
            source.Focus();
        }

        internal bool HasDraft { get { return source.Text.Length>0 || custom.Text.Length>0; } }

        internal void OpenDraft(string text)
        {
            lowercase.IsChecked = true;
            ReplaceDraft(custom, "");
            ReplaceDraft(source, text ?? "");
        }

        static void ReplaceDraft(TextBox field, string text)
        {
            field.IsUndoEnabled = false;
            field.Text = text;
            field.IsUndoEnabled = true;
        }
    }
}
