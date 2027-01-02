using System;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;

namespace Flow
{
    public sealed partial class AskPane
    {

        readonly TextBlock checkout = Kit.Label("No project selected", 12);
        Button conversationButton;
        readonly TextBlock turnCount = Kit.Label("", 12);
        readonly TextBlock introTitle = Kit.Label("Ask about your project", 26, true);
        readonly TextBlock introCaption = Kit.Label("", 14);
        readonly TextBlock draftHint = Kit.Label("", 15);
        readonly TextBlock readingStatus = Kit.Label("", 13, true);
        readonly Border composer = new Border();
        StackPanel intro, composerContent;
        DockPanel projectEntry, turnToolbar, actionRow;
        WrapPanel examples, playbackRow;
        Button grillExample;
        Button chooseProject, changeProject, newChat, voiceOptions, clearDraft, stopAudio;
        Popup voiceMenu;
        Paragraph pendingQuestion;
        int turns;
        bool wrapPrepared;

        void BuildLayout()
        {
            Background = Kit.Paper;
            var layout = new DockPanel();
            Children.Add(layout);
            var header = new Border {
                BorderBrush = Kit.Edge, BorderThickness = new Thickness(0,0,0,1),
                Padding = new Thickness(20,8,20,9), Child = options
            };
            DockPanel.SetDock(header, Dock.Top);
            layout.Children.Add(header);
            var headerRow = new DockPanel();
            var tools = Line();
            tools.HorizontalAlignment = HorizontalAlignment.Right;
            newChat = Kit.Btn("New chat", NewChat);
            newChat.ToolTip = "Start a new conversation (Ctrl + N)";
            changeProject = Kit.Btn("Change project", Choose);
            tools.Children.Add(newChat);
            providerButton = Kit.Btn("AI provider", ProviderPicker);
            AutomationProperties.SetName(providerButton, "Choose AI provider");
            tools.Children.Add(providerButton);
            providers.Visibility = Visibility.Collapsed;
            tools.Children.Add(providers);
            tools.Children.Add(changeProject);
            checkout.Foreground = Kit.Muted;
            checkout.TextWrapping = TextWrapping.NoWrap;
            checkout.TextTrimming = TextTrimming.CharacterEllipsis;
            checkout.Margin = new Thickness(3,2,3,0);
            var conversationPicker = new StackPanel { Width = 190, Margin = new Thickness(0,0,6,0) };
            conversationButton = ConversationButton();
            conversationButton.HorizontalAlignment = HorizontalAlignment.Left;
            conversationPicker.Children.Add(conversationButton);
            chats.Width = Double.NaN;
            chats.HorizontalAlignment = HorizontalAlignment.Stretch;
            chats.Margin = new Thickness(3,0,4,0);
            conversationPicker.Children.Add(chats);
            conversationPicker.Children.Add(checkout);
            DockPanel.SetDock(conversationPicker, Dock.Left);
            headerRow.Children.Add(conversationPicker);
            headerRow.Children.Add(tools);
            options.Children.Add(headerRow);
            tools.Children.Add(remove);

            projectEntry = new DockPanel { Margin = new Thickness(0,6,0,0) };
            var open = Kit.Btn("Open", Open);
            open.ToolTip = "Open the Git checkout at the entered path";
            DockPanel.SetDock(open,Dock.Right);
            projectEntry.Children.Add(open);
            projectEntry.Children.Add(project);
            options.Children.Add(projectEntry);
            project.KeyDown += delegate(object sender, KeyEventArgs e) {
                if (e.Key != Key.Enter || !open.IsEnabled) return;
                e.Handled = true;
                Open();
            };

            var composerRegion = new StackPanel { Margin = new Thickness(28,0,28,15) };
            DockPanel.SetDock(composerRegion, Dock.Bottom);
            layout.Children.Add(composerRegion);
            composer.Padding = new Thickness(11,8,11,8);
            composer.Background = Kit.Paper;
            composer.BorderBrush = Kit.Edge;
            composer.BorderThickness = new Thickness(1);
            composer.CornerRadius = new CornerRadius(16);
            composerContent = new StackPanel();
            composer.Child = composerContent;
            composerRegion.Children.Add(composer);
            if (!Kit.Dark && !SystemParameters.HighContrast) composer.Effect = new System.Windows.Media.Effects.DropShadowEffect {
                ShadowDepth = 1, BlurRadius = 18, Opacity = .13, Color = Color.FromRgb(55, 46, 80)
            };
            status.Margin = new Thickness(4,2,4,3);
            status.Foreground = Kit.Muted;
            var statusStyle = new Style(typeof(TextBlock));
            var emptyStatus = new DataTrigger {
                Binding = new Binding("Text") { RelativeSource = RelativeSource.Self }, Value = ""
            };
            emptyStatus.Setters.Add(new Setter(VisibilityProperty, Visibility.Collapsed));
            statusStyle.Triggers.Add(emptyStatus);
            status.Style = statusStyle;
            composerContent.Children.Add(status);
            var identity = Line(name, trust, grill);
            grill.ToolTip = "Explore an idea one question at a time in a named chat";
            composerContent.Children.Add(identity);
            composerContent.Children.Add(interview);

            stopAudio = Kit.Btn("Stop audio", delegate {
                if (automatic || voiceChat.IsChecked == true) Stop();
                else EndSpeech();
            });
            AutomationProperties.SetName(stopAudio, "Stop audio");
            playbackRow = Line(readingStatus, pause, stopAudio);
            readingStatus.Foreground = Kit.Highlight;
            composerContent.Children.Add(playbackRow);

            var input = new Grid { Margin = new Thickness(3,1,3,3) };
            draft.Margin = new Thickness(0);
            draft.BorderThickness = new Thickness(0);
            draft.Padding = new Thickness(5,4,5,4);
            draft.TextChanged += delegate { draft.Background = Kit.Paper; };
            draft.IsKeyboardFocusedChanged += delegate {
                draft.Background = Kit.Paper;
                composer.BorderBrush = draft.IsKeyboardFocused ? Kit.Accent : Kit.Edge;
            };
            draft.Background = Kit.Paper;
            draft.FontSize = 15;
            draftHint.Foreground = Kit.Muted;
            draftHint.Margin = new Thickness(5,4,12,0);
            draftHint.VerticalAlignment = VerticalAlignment.Top;
            draftHint.IsHitTestVisible = false;
            input.Children.Add(draft);
            input.Children.Add(draftHint);
            composerContent.Children.Add(input);
            clearDraft = Kit.Btn("Clear", delegate { draft.Clear(); Update(); });
            record.ToolTip = "Dictate a question (Ctrl + Shift + R)";
            voiceOptions = Kit.Btn("Voice chat ▾", delegate { voiceMenu.IsOpen = !voiceMenu.IsOpen; });
            AutomationProperties.SetName(voiceOptions, "Voice options");
            voiceOptions.ToolTip = "Voice chat and spoken answers";
            var speechChoices = new StackPanel { Width = 278 };
            speechChoices.Children.Add(Kit.Label("Voice chat", 15, true));
            var review = Kit.Label("Speak when the mic turns on. Review each draft and press Send.", 13);
            review.Foreground = Kit.Muted;
            speechChoices.Children.Add(review);
            speechChoices.Children.Add(voiceChat);
            speechChoices.Children.Add(hands);
            speechChoices.Children.Add(aloud);
            speechChoices.Children.Add(playback);
            speechChoices.Children.Add(Kit.Btn("Reply voice", delegate { voiceMenu.IsOpen = false; ReplyVoicePicker(); }));
            voiceMenu = new Popup {
                StaysOpen = false, PlacementTarget = voiceOptions, Placement = PlacementMode.Top,
                AllowsTransparency = true, Child = new Border {
                    Background = Kit.Paper, BorderBrush = Kit.Edge, BorderThickness = new Thickness(1),
                    CornerRadius = new CornerRadius(12), Padding = new Thickness(12), Child = speechChoices
                }
            };
            voiceMenu.Opened += delegate { voiceChat.Focus(); };
            speechChoices.PreviewKeyDown += delegate(object sender, KeyEventArgs e) {
                if (e.Key != Key.Escape) return;
                e.Handled = true;
                voiceMenu.IsOpen = false;
                voiceOptions.Focus();
            };
            playback.Click += delegate { voiceMenu.IsOpen = false; };
            cancel.ToolTip = "Stop and keep the draft (Esc)";
            actionRow = new DockPanel();
            DockPanel.SetDock(send, Dock.Right);
            send.HorizontalAlignment = HorizontalAlignment.Right;
            AutomationProperties.SetName(send, "Send");
            send.Background = Kit.Accent;
            send.BorderBrush = Kit.Accent;
            actionRow.Children.Add(send);
            actionRow.Children.Add(Line(record, voiceOptions, attach, clearDraft, cancel));
            composerContent.Children.Add(actionRow);
            notice.Foreground = Kit.Muted;
            notice.TextAlignment = TextAlignment.Center;
            notice.Margin = new Thickness(2,6,2,0);
            composerRegion.Children.Add(notice);

            turnToolbar = new DockPanel { Margin = new Thickness(30,6,30,0) };
            DockPanel.SetDock(turnToolbar, Dock.Top);
            var navigation = Line(Kit.Btn("First", log.ScrollToHome), Kit.Btn("Latest", log.ScrollToEnd));
            DockPanel.SetDock(navigation, Dock.Right);
            turnToolbar.Children.Add(navigation);
            turnCount.Foreground = Kit.Muted;
            turnToolbar.Children.Add(turnCount);
            layout.Children.Add(turnToolbar);

            var body = new Grid { Margin = new Thickness(28,6,28,8) };
            log.Margin = new Thickness(3,0,3,0);
            log.BorderThickness = new Thickness(0);
            log.Background = Brushes.Transparent;
            log.Foreground = Kit.Ink;
            AutomationProperties.SetName(log, "Conversation");
            body.Children.Add(log);
            intro = new StackPanel { VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center, MaxWidth = 510 };
            introTitle.Foreground = Kit.Ink;
            introTitle.TextAlignment = TextAlignment.Center;
            introCaption.Foreground = Kit.Muted;
            introCaption.TextAlignment = TextAlignment.Center;
            intro.Children.Add(AskWaveform());
            intro.Children.Add(introTitle);
            intro.Children.Add(introCaption);
            chooseProject = Kit.Btn("Choose project", Choose, true);
            chooseProject.Background = chooseProject.BorderBrush = Kit.Accent;
            chooseProject.Margin = new Thickness(0,12,0,0);
            chooseProject.HorizontalAlignment = HorizontalAlignment.Center;
            intro.Children.Add(chooseProject);
            examples = Line(
                Kit.Btn("How does this project work?", delegate { UseExample("How does this project work?"); }),
                Kit.Btn("What changed recently?", delegate { UseExample("What changed recently?"); }));
            examples.Margin = new Thickness(0,10,0,0);
            examples.HorizontalAlignment = HorizontalAlignment.Center;
            intro.Children.Add(examples);
            grillExample = Kit.Btn("Try a project setup example", delegate {
                UseExample("I want to improve this project’s setup for new contributors.");
            });
            grillExample.HorizontalAlignment = HorizontalAlignment.Center;
            intro.Children.Add(grillExample);
            body.Children.Add(intro);
            layout.Children.Add(body);
            PreviewKeyDown += OnAskKeyDown;
        }

        string ProviderLabel()
        {
            return selectedProvider == null ? "Your CLI" : Bridge.Text(selectedProvider, "label");
        }

        void UseExample(string example)
        {
            if (draft.Text.Length != 0 || draft.IsReadOnly) return;
            draft.Text = example;
            draft.CaretIndex = draft.Text.Length;
            draft.Focus();
        }

        void OnAskKeyDown(object sender, KeyEventArgs e)
        {
            if (e.Handled) return;
            var modifier = Keyboard.Modifiers;
            if (e.Key == Key.Enter && modifier == ModifierKeys.Control && send.IsEnabled) SubmitDraft();
            else if (e.Key == Key.R && modifier == (ModifierKeys.Control | ModifierKeys.Shift) && record.IsEnabled) Record();
            else if (e.Key == Key.N && modifier == ModifierKeys.Control && newChat.IsEnabled) NewChat();
            else if (e.Key == Key.Escape && modifier == ModifierKeys.None && !chats.IsDropDownOpen && cancel.IsEnabled) Stop();
            else return;
            e.Handled = true;
        }

        void NewChat()
        {
            if (chats.SelectedIndex > 0) chats.SelectedIndex = 0;
            else {
                Stop();
                ResetChat();
                restored = true;
                status.Text = "Ready";
                Update();
            }
            draft.Focus();
        }

        void UpdateLayout(bool ready, bool valid, bool linked)
        {
            checkout.Text = repo.Length == 0 ? "No project selected" : System.IO.Path.GetFileName(repo.TrimEnd('\\', '/'));
            if (checkout.Text.Length == 0) checkout.Text = repo;
            checkout.ToolTip = repo.Length == 0 ? checkout.Text : repo;
            conversationButton.Content = "▢  Conversations  " + owners.Count + "  ⌄";
            conversationButton.IsEnabled = valid && ready;
            if (!conversationButton.IsEnabled) conversationsPopup.IsOpen = false;
            providerButton.Content = selectedProvider == null ? "AI provider" : "☷  " + ProviderLabel();
            send.Content = selectedProvider == null ? "↑  Send" : "↑  Send to " + ProviderLabel();
            send.Background = send.IsEnabled ? Kit.Accent : Kit.Paper;
            send.BorderBrush = send.IsEnabled ? Kit.Accent : Kit.Edge;
            send.Foreground = send.IsEnabled ? Brushes.White : Kit.Muted;
            projectEntry.Visibility = valid ? Visibility.Collapsed : Visibility.Visible;
            changeProject.Visibility = valid ? Visibility.Visible : Visibility.Collapsed;
            newChat.Visibility = valid ? Visibility.Visible : Visibility.Collapsed;
            newChat.IsEnabled = linked || draft.Text.Length == 0;
            remove.Visibility = linked ? Visibility.Visible : Visibility.Collapsed;
            name.Visibility = valid && !linked ? Visibility.Visible : Visibility.Collapsed;
            trust.Visibility = grill.Visibility = valid ? Visibility.Visible : Visibility.Collapsed;
            cancel.Visibility = cancel.IsEnabled ? Visibility.Visible : Visibility.Collapsed;
            clearDraft.Visibility = draft.Text.Length != 0 && ready ? Visibility.Visible : Visibility.Collapsed;
            attach.Visibility = attach.IsEnabled || annotation != null ? Visibility.Visible : Visibility.Collapsed;
            draftHint.Text = grill.IsChecked == true ? "Describe your idea…" :
                provider == "" ? "Type or dictate a question…" : "Ask " + ProviderLabel() + " a question or request a change…";
            draftHint.Visibility = draft.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
            if (!valid) voiceMenu.IsOpen = false;
            voiceOptions.IsEnabled = valid && ready;
            record.IsEnabled &= valid;
            draft.IsReadOnly = busy || !valid;
            chooseProject.IsEnabled = ready;
            chooseProject.Visibility = valid ? Visibility.Collapsed : Visibility.Visible;
            examples.Visibility = valid && restored && grill.IsChecked != true ? Visibility.Visible : Visibility.Collapsed;
            examples.IsEnabled = grillExample.IsEnabled = ready && draft.Text.Length == 0;
            grillExample.Visibility = valid && restored && grill.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
            introTitle.Text = !valid ? "Ask about your project" :
                !restored ? (busy ? "Opening conversation…" : "Conversation unavailable") :
                grill.IsChecked == true ? "What idea should we explore?" : "What would you like to do?";
            introCaption.Text = !valid ? "Choose a Git project you trust. " + ProviderLabel() + " can run commands and edit files if its permissions allow." :
                !restored ? "Refresh conversations to reconnect to this checkout." :
                grill.IsChecked == true ? "Describe your idea by voice or text and answer one question at a time." :
                "Ask a question or request a change by voice or text. Review your draft before sending.";
            UpdateConversationLayout();
            UpdatePlaybackLayout();
        }

        void UpdateConversationLayout()
        {
            bool hasMessages = turns > 0 || pendingQuestion != null || preview != null;
            intro.Visibility = hasMessages ? Visibility.Collapsed : Visibility.Visible;
            turnToolbar.Visibility = turns == 0 ? Visibility.Collapsed : Visibility.Visible;
            turnCount.Text = turns + (turns == 1 ? " turn" : " turns");
        }

        void UpdatePlaybackLayout()
        {
            bool reading = pause.IsEnabled;
            bool active = reading || automatic || voiceChat.IsChecked == true;
            playbackRow.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            pause.Visibility = reading ? Visibility.Visible : Visibility.Collapsed;
            stopAudio.Content = automatic ? "End hands-free" : voiceChat.IsChecked == true ? "End voice chat" : "Stop audio";
            readingStatus.Text = reading ? (paused ? "Playback paused" : "Reading aloud") :
                (automatic ? "Hands-free" : "Voice chat");
        }

        Paragraph QuestionBubble(string question)
        {
            return new Paragraph(new Run(question)) {
                Background = Kit.Selected, Foreground = Kit.Ink, TextAlignment = TextAlignment.Right,
                Padding = new Thickness(14,9,14,9), Margin = new Thickness(84,10,0,8)
            };
        }

        void AddReplyHeading(FormattedReply reply, string answer, bool plan)
        {
            string label = plan ? "Plan for review" : chat != null ? owners[chat] : ProviderLabel();
            var read = Kit.Btn("Read aloud", delegate {
                if (playingReply == reply) EndSpeech();
                else Speak(false, reply);
            });
            read.SetBinding(IsEnabledProperty, new Binding("IsEnabled") { Source = playback });
            var copy = Kit.Btn("Copy", delegate {
                try { Clipboard.SetText(answer); }
                catch (System.Runtime.InteropServices.ExternalException) { Kit.ShowError("Could not copy the reply."); }
            });
            AutomationProperties.SetName(copy, "Copy answer");
            var title = Kit.Label(label, 13, true);
            title.Foreground = Kit.Highlight;
            var heading = new Paragraph(new InlineUIContainer(Line(title,read,copy))) {
                Margin = new Thickness(0,0,0,4)
            };
            if (reply.Content.Blocks.FirstBlock == null) reply.Content.Blocks.Add(heading);
            else reply.Content.Blocks.InsertBefore(reply.Content.Blocks.FirstBlock, heading);
        }
    }
}
