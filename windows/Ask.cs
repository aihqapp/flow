using System;
using System.Collections.Generic;
using System.Linq;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using Map = System.Collections.Generic.Dictionary<string, object>;
using Forms = System.Windows.Forms;

namespace Flow
{
    public sealed partial class AskPane : Grid
    {
        readonly TextBox project = Kit.Field("Path to a trusted Git checkout");
        readonly TextBox name = Kit.Field("Optional chat name");
        readonly TextBox draft = Kit.Field("Ask about this project", true);
        readonly TextBlock status = Kit.Label("Choose a trusted Git checkout.");
        readonly TextBlock notice = Kit.Label("", 12);
        readonly TextBlock effective = Kit.Label("", 12);
        readonly Button configure, attach;
        string annotation;
        object selectedProvider;
        readonly ComboBox providers = Picker(145), chats = Picker(210), decisions = Picker(195);
        readonly CheckBox trust = Toggle("I trust this checkout"), grill = Toggle("Grill me"),
            voiceChat = Toggle("Voice chat"), clarify = Toggle("Clarify"), aloud = Toggle("Read replies");
        readonly StackPanel options = new StackPanel();
        readonly WrapPanel interview;
        readonly RichTextBox log = new RichTextBox();
        readonly Button remove, send, record, hands, cancel, playback, pause;
        readonly DispatcherTimer timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        readonly Dictionary<string,string> owners = new Dictionary<string,string>();
        readonly Dictionary<Tuple<string,string>,string> drafts = new Dictionary<Tuple<string,string>,string>();
        readonly List<KeyValuePair<string,string>> answers = new List<KeyValuePair<string,string>>();
        string repo = "", key = "", provider = "", chat, thread, prompt, spoken;
        bool changing, listening, automatic, busy, restored, internalDraft, started, paused;
        int generation, remaining;
        int playbackGeneration;
        InterruptibleSpeech interruptibleSpeech;
        Session current;
        Window host;
        Section preview;
        FormattedReply lastReply;
        FormattedReply playingReply;
        readonly System.Text.StringBuilder pending = new System.Text.StringBuilder();
        readonly DispatcherTimer redraw = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(120) };

        static ComboBox Picker(double width)
        {
            return new ComboBox { Width = width, Margin = new Thickness(4), Padding = new Thickness(5),
                                  VerticalContentAlignment = VerticalAlignment.Center };
        }

        static CheckBox Toggle(string label)
        {
            return new CheckBox { Content = label, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(6) };
        }

        static WrapPanel Line(params UIElement[] children)
        {
            var panel = new WrapPanel();
            foreach (var child in children) panel.Children.Add(child);
            return panel;
        }

        public AskPane()
        {
            name.Width = 145;
            name.MaxLength = 64;
            name.ToolTip = "Leave blank for one question. To save, enter a lowercase name using letters, numbers, - or _.";
            remove = Kit.Btn("Delete", Delete);
            configure = Kit.Btn("Model settings", ModelSettings);
            providers.ToolTip = "Changes Flow's default CLI. Use the original provider to continue a saved chat.";
            chats.ToolTip = "Saved conversations for this checkout";
            AutomationProperties.SetName(providers, "AI provider");
            AutomationProperties.SetName(chats, "Saved conversations");
            AutomationProperties.SetName(decisions, "Interview decisions");

            status.TextWrapping = TextWrapping.Wrap;
            interview = Line(clarify, decisions, Kit.Btn("Revisit", Revisit), Kit.Btn("Wrap up", delegate {
                if (draft.Text.Length > 0) return;
                draft.Text = "Wrap up";
                wrapPrepared = true;
                status.Text = "Send to get a plan for review.";
                draft.Focus();
                Update();
            }));
            draft.MinHeight = 56;
            draft.MaxHeight = 98;
            draft.AcceptsReturn = true;
            draft.TextWrapping = TextWrapping.Wrap;
            draft.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
            send = Kit.Btn("Send", SubmitDraft, true);
            send.ToolTip = "Ctrl + Enter";
            record = Kit.Btn("Speak", delegate { Record(); });
            hands = Kit.Btn("Hands-free", StartHands);
            cancel = Kit.Btn("Cancel", Stop);
            playback = Kit.Btn("Read last", delegate { Speak(false); });
            pause = Kit.Btn("Pause", delegate {
                paused = !paused;
                pause.Content = paused ? "Resume" : "Pause";
                if (interruptibleSpeech != null) {
                    if (paused) interruptibleSpeech.Pause(); else interruptibleSpeech.Resume();
                } else {
                    if (paused) Voice.Pause(); else Voice.Resume();
                }
                UpdatePlaybackLayout();
            });
            pause.IsEnabled = false;
            voiceChat.ToolTip = "Detect pauses, speak the reply and listen again. Each draft waits for Send.";
            voiceChat.Checked += delegate {
                Update();
                if (voiceMenu.IsOpen) {
                    voiceMenu.IsOpen = false;
                    if (draft.Text.Length == 0 && record.IsEnabled) Record();
                }
            };
            voiceChat.Unchecked += delegate { Update(); };
            attach = Kit.Btn("Attach PNG", delegate {
                trust.IsChecked = false;
                if (annotation != null) annotation = null;
                else annotation = Annotation.Review(host,repo,chat ?? name.Text.Trim());
                Update();
            });
            attach.ToolTip = "For named Codex chats. Attach a locally edited PNG up to 1 MiB.";
            log.IsReadOnly = true;
            // Only our fixed Copy / Read aloud actions are embedded controls.
            // FormattedReply renders links and provider text as inert runs.
            log.IsDocumentEnabled = true;
            log.IsUndoEnabled = false;
            redraw.Tick += delegate { RenderPreview(); };
            log.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
            log.Document.PagePadding = new Thickness(0);
            log.Document.FontFamily = new FontFamily("Segoe UI");
            log.Document.FontSize = 15;
            log.Document.Blocks.Clear();
            BuildLayout();
            project.Text = Kit.Load("askRepo");
            project.TextChanged += delegate { annotation = null; trust.IsChecked = false; Update(); };
            name.TextChanged += delegate { annotation = null; trust.IsChecked = false; Update(); };
            trust.Checked += delegate { Update(); };
            trust.Unchecked += delegate {
                if (automatic) Stop();
                Update();
            };
            grill.Checked += delegate { decisions.SelectedIndex = -1; Update(); };
            grill.Unchecked += delegate {
                if (wrapPrepared) draft.Clear();
                decisions.SelectedIndex = -1;
                Update();
            };
            decisions.SelectionChanged += delegate { Update(); };
            draft.TextChanged += delegate {
                if (draft.Text != "Wrap up") wrapPrepared = false;
                if (!internalDraft && automatic) EndSpeech();
                Update();
            };
            providers.SelectionChanged += delegate {
                if (changing || providers.SelectedItem == null) return;
                trust.IsChecked = false;
                annotation = null;
                provider = "";
                Providers((string)((ComboBoxItem)providers.SelectedItem).Tag, null);
            };
            chats.SelectionChanged += delegate {
                if (changing || chats.SelectedItem == null) return;
                SelectChat((ComboBoxItem)chats.SelectedItem);
            };
            timer.Tick += delegate {
                if (!Active()) { Stop(); return; }
                if (--remaining == 0) { timer.Stop(); Ask(null); }
                else status.Text = "Sending in " + remaining + (remaining == 1 ? " second." : " seconds.") + " Edit or cancel to keep draft.";
            };
            Loaded += delegate {
                host = Window.GetWindow(this);
                if (host != null) host.Deactivated += Deactivated;
                if (started) return;
                started = true;
                if (project.Text.Trim().Length != 0) Open(); else Providers(null, null);
            };
            Unloaded += delegate {
                if (host != null) host.Deactivated -= Deactivated;
                Stop();
            };
            IsVisibleChanged += delegate { if (!IsVisible) Stop(); };
            Update();
        }

        void Deactivated(object sender, EventArgs args)
        {
            if (automatic || listening || voiceChat.IsChecked == true) Stop();
        }

        bool Active() { return IsVisible && host != null && host.IsActive; }

        void Update()
        {
            bool ready = !busy && !automatic;
            bool linked = chat != null;
            bool valid = key != "" && project.Text.Trim() == repo;
            bool available = valid && restored && provider != "" && (!linked || owners[chat] == provider);
            options.IsEnabled = ready;
            configure.IsEnabled = selectedProvider != null && provider != "";
            name.IsEnabled = !linked && valid;
            chats.IsEnabled = valid;
            remove.IsEnabled = valid && linked;
            trust.IsEnabled = ready && available;
            grill.IsEnabled = ready && annotation == null && (linked || name.Text.Trim().Length > 0);
            interview.Visibility = grill.IsChecked == true && prompt != null ? Visibility.Visible : Visibility.Collapsed;
            interview.IsEnabled = ready;
            clarify.IsEnabled = decisions.SelectedIndex < 0;
            draft.IsReadOnly = busy;
            send.IsEnabled = ready && available && trust.IsChecked == true && draft.Text.Trim().Length != 0;
            voiceChat.IsEnabled = ready;
            bool extend = automatic && !busy && (timer.IsEnabled || pause.IsEnabled);
            record.IsEnabled = listening || ready || extend;
            record.Content = listening ? "Finish" : extend ? "Keep talking" : "Speak";
            attach.IsEnabled = ready && available && provider == "codex" && grill.IsChecked != true &&
                (linked || name.Text.Trim().Length > 0);
            attach.Content = annotation == null ? "Attach PNG" : "Remove PNG";
            hands.IsEnabled = ready && voiceChat.IsChecked != true && available && annotation == null && trust.IsChecked == true && draft.Text.Length == 0;
            cancel.IsEnabled = busy || automatic;
            playback.IsEnabled = ready && !String.IsNullOrEmpty(spoken);
            notice.Text = !valid ? "Open a Git checkout to load chats." :
                linked && owners[chat] != provider ? "Select " + owners[chat] + " to continue this conversation." :
                provider == "" ? "Choose an installed AI provider." :
                !linked && name.Text.Trim() == "" ? "Enter a chat name to save and continue. The CLI can run commands and edit files if allowed." :
                provider == "codex" ? "Flow links to the local Codex session. Codex can run commands and edit files if allowed." :
                "Flow saves this chat locally and sends recent exchanges to " + ProviderLabel() + ". The CLI can run commands and edit files if allowed.";
            UpdateLayout(ready, valid, linked);
        }

        void Disarm()
        {
            timer.Stop();
            if (automatic) status.Text = "Hands-free stopped.";
            automatic = false;
            Update();
        }

        public void Stop()
        {
            generation++;
            var session = current;
            current = null;
            if (session != null) session.Cancel();
            if (busy || automatic) status.Text = "Stopped. Review the draft before sending.";
            busy = listening = false;
            EndSpeech();
            ClearPreview();
            trust.IsChecked = false;
            voiceChat.IsChecked = false;
            Update();
        }

        // A cancelled helper may exit after another chat has opened.
        void Request(object request, string expected, Action<Map> complete)
        {
            int token = ++generation;
            var started = System.Diagnostics.Stopwatch.StartNew();
            string stage = "Starting", counts = "";
            var elapsed = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            elapsed.Tick += delegate {
                if (token != generation) { elapsed.Stop(); return; }
                status.Text = provider + " · " + stage + " · " + (int)started.Elapsed.TotalSeconds + "s" + counts;
            };
            if (expected == "answer") elapsed.Start();
            busy = true;
            Update();
            Map final = null;
            string failure = null;
            current = Bridge.Run(request, delegate(Map data) {
                if (token != generation) return;
                string kind = Bridge.Text(data, "event");
                if (kind == expected) final = data;
                if (kind == "error") failure = Bridge.Text(data, "text");
                if (kind == "cancelled") failure = "Cancelled.";
                if (kind == "progress") {
                    stage = Bridge.Text(data,"stage");
                    object activity = Bridge.Get(data,"activity");
                    if (activity != null) {
                        counts = "";
                        foreach (string field in new[] {"command","read","search","agent","tool"}) {
                            var count = Bridge.Text(activity,field);
                            if (count != "" && count != "0") counts += "   " + field + " " + count;
                        }
                    }
                    status.Text = provider + " · " + stage + counts;
                }
                if (kind == "speech") {
                    string chunk = Bridge.Text(data, "text");
                    // Bound repeated layout while keeping the final answer authoritative.
                    if (chunk.Length > 0 && pending.Length < 8192) {
                        int count = Math.Min(8192 - pending.Length, chunk.Length);
                        pending.Append(chunk, 0, count);
                        if (Char.IsHighSurrogate(chunk[count - 1])) pending[pending.Length - 1] = '…';
                        if (!redraw.IsEnabled) redraw.Start();
                    }
                }
            }, delegate(string error) {
                if (token != generation) return;
                elapsed.Stop();
                current = null;
                busy = false;
                ClearPreview();
                if (!String.IsNullOrEmpty(failure)) error = failure;
                if (!String.IsNullOrEmpty(error) || final == null) {
                    Disarm();
                    status.Text = String.IsNullOrEmpty(error) ? "Flow returned no " + expected + ". Open the checkout again." : error;
                } else {
                    status.Text = "";
                    complete(final);
                }
                Update();
            }, expected == "answer");
        }

        void RenderPreview()
        {
            redraw.Stop();
            if (pending.Length == 0) return;
            if (preview != null) log.Document.Blocks.Remove(preview);
            preview = FormattedReply.Render(pending.ToString()).Content;
            preview.Foreground = Kit.Muted;
            log.Document.Blocks.Add(preview);
            UpdateConversationLayout();
            log.ScrollToEnd();
        }

        void ClearPreview()
        {
            redraw.Stop();
            pending.Clear();
            if (preview != null) log.Document.Blocks.Remove(preview);
            preview = null;
            if (pendingQuestion != null) log.Document.Blocks.Remove(pendingQuestion);
            pendingQuestion = null;
            UpdateConversationLayout();
        }

        static object[] Items(object data, string property)
        {
            var values = Bridge.Get(data, property) as System.Collections.IEnumerable;
            return values == null ? new object[0] : values.Cast<object>().ToArray();
        }

        void Providers(string select, Action next, object changes = null)
        {
            status.Text = "Checking CLI providers…";
            Request(changes ?? new { op = "providers", select }, "providers", delegate(Map data) {
                changing = true;
                providers.Items.Clear();
                string selected = Bridge.Text(data, "selected");
                provider = "";
                selectedProvider = null;
                effective.Text = "";
                foreach (object entry in Items(data, "providers")) {
                    string id = Bridge.Text(entry, "id");
                    bool installed = true.Equals(Bridge.Get(entry, "installed"));
                    var item = new ComboBoxItem { Content = Bridge.Text(entry, "label") + (installed ? "" : " (missing)"),
                                                 Tag = id, IsEnabled = installed };
                    providers.Items.Add(item);
                    if (selected == id && installed) {
                        providers.SelectedItem = item;
                        provider = id;
                        selectedProvider = entry;
                        effective.Text = true.Equals(Bridge.Get(entry, "optionsInvalid"))
                            ? "Invalid options. Review model settings."
                            : "Model: " + Effective(entry, "model", "defaultModel") +
                              "    Reasoning: " + Effective(entry, "effort", "defaultEffort");
                    }
                }
                changing = false;
                if (true.Equals(Bridge.Get(data, "effortReset"))) status.Text = "Reasoning effort reset for this model.";
                if (next != null) next();
            });
        }

        static string Effective(object entry, string key, string fallback)
        {
            string option = Bridge.Text(entry, key);
            if (option != "") return option;
            string inherited = Bridge.Text(entry, fallback);
            return inherited == "" ? "CLI default" : inherited + " (CLI default)";
        }

        void ModelSettings()
        {
            var entry = selectedProvider;
            var dialog = new Window {
                Title = "Flow · " + Bridge.Text(entry, "label"), Owner = host, Width = 455,
                ResizeMode = ResizeMode.NoResize, WindowStartupLocation = WindowStartupLocation.CenterOwner,
                SizeToContent = SizeToContent.Height, ShowInTaskbar = false
            };
            var box = new StackPanel { Margin = new Thickness(18) };
            dialog.Content = box;
            var models = Picker(380);
            var efforts = Picker(380);
            System.Windows.Automation.AutomationProperties.SetName(models, "Model");
            System.Windows.Automation.AutomationProperties.SetName(efforts, "Reasoning effort");
            models.IsEditable = true.Equals(Bridge.Get(entry, "customModel"));
            models.IsTextSearchEnabled = !models.IsEditable;
            models.Items.Add("");
            foreach (string model in Items(entry, "models").OfType<string>()) models.Items.Add(model);
            string currentModel = Bridge.Text(entry, "model");
            if (!models.Items.Contains(currentModel)) models.Items.Add(currentModel);
            models.SelectedItem = currentModel;
            Action loadEfforts = delegate {
                string selected = models.SelectedItem as string ?? models.Text;
                string previous = efforts.SelectedItem as string ?? Bridge.Text(entry, "effort");
                efforts.Items.Clear();
                efforts.Items.Add("");
                var catalog = Bridge.Get(entry, "modelEfforts");
                var choices = Bridge.Get(catalog, selected) != null ? Items(catalog, selected) : Items(entry, "efforts");
                foreach (string effort in choices.OfType<string>()) efforts.Items.Add(effort);
                efforts.SelectedItem = efforts.Items.Contains(previous) ? previous : "";
            };
            models.SelectionChanged += delegate { loadEfforts(); };
            loadEfforts();
            box.Children.Add(Kit.Label("Model", 15, true));
            box.Children.Add(models);
            box.Children.Add(Kit.Label("Reasoning effort", 15, true));
            box.Children.Add(efforts);
            box.Children.Add(Kit.Label("Blank uses the CLI default. Saving updates this CLI across Flow on this PC. Refresh asks the CLI for its model list."));
            object changes = null;
            box.Children.Add(Line(
                Kit.Btn("Refresh", delegate {
                    changes = new { op = "providers", refresh = provider };
                    dialog.DialogResult = true;
                }),
                Kit.Btn("Use defaults", delegate {
                    models.SelectedIndex = 0;
                    efforts.SelectedIndex = 0;
                }),
                Kit.Btn("Cancel", delegate { dialog.DialogResult = false; }),
                Kit.Btn("Save", delegate {
                    changes = new { op = "providers", configure = provider, model = models.Text.Trim(),
                                    effort = efforts.SelectedItem as string ?? "" };
                    dialog.DialogResult = true;
                }, true)));
            if (dialog.ShowDialog() == true) {
                trust.IsChecked = false;
                Providers(null, null, changes);
            }
        }

        void Choose()
        {
            using (var dialog = new Forms.FolderBrowserDialog { Description = "Choose a trusted Git checkout", ShowNewFolderButton = false }) {
                if (dialog.ShowDialog() != Forms.DialogResult.OK) return;
                project.Text = dialog.SelectedPath;
                Open();
            }
        }

        void Open()
        {
            Stop();
            StoreDraft();
            repo = project.Text.Trim();
            key = "";
            ResetChat();
            Providers(null, delegate {
                if (repo == "") return;
                status.Text = "Loading saved conversations…";
                Request(new { op = "list", repo, previews = true }, "list", delegate(Map data) {
                    key = Bridge.Text(data, "key");
                    Kit.Save("askRepo", repo);
                    changing = true;
                    owners.Clear();
                    chats.Items.Clear();
                    chats.Items.Add(new ComboBoxItem { Content = "New conversation" });
                    foreach (string id in Items(data, "names")) {
                        object summary = Bridge.Get(Bridge.Get(data, "summaries"), id);
                        string owner = summary == null ? "codex" : Bridge.Text(summary, "provider");
                        string title = summary == null ? "" : Bridge.Text(summary, "title");
                        AddChat(id, owner, Bridge.Text(Bridge.Get(data, "threads"), id), title);
                    }
                    chats.SelectedIndex = 0;
                    changing = false;
                    restored = true;
                    RestoreDraft();
                    status.Text = provider == "" ? "Choose an installed AI CLI." : "Ready";
                });
            });
        }

        // Never carry an unsent draft into a different checkout or chat.
        // Keep it in memory only, scoped to the last verified revision.
        void StoreDraft()
        {
            if (key == "") { draft.Clear(); return; }
            if (draft.Text == "") return;
            drafts[Tuple.Create(key, thread)] = draft.Text;
            draft.Clear();
        }

        void RestoreDraft()
        {
            string saved;
            var id = Tuple.Create(key, thread);
            if (draft.Text == "" && drafts.TryGetValue(id, out saved)) {
                draft.Text = saved;
                drafts.Remove(id);
            }
        }

        void AddChat(string id, string owner, string expected, string title)
        {
            owners[id] = owner;
            chats.Items.Add(new ComboBoxItem { Content = id + " · " + owner, Tag = expected, DataContext = id, ToolTip = title });
        }

        void ResetChat()
        {
            annotation = null;
            draft.IsUndoEnabled = false;
            draft.IsUndoEnabled = true;
            chat = thread = spoken = prompt = null;
            lastReply = null;
            restored = false;
            wrapPrepared = false;
            name.Clear();
            log.Document.Blocks.Clear();
            turns = 0;
            grill.IsChecked = clarify.IsChecked = false;
            answers.Clear();
            decisions.Items.Clear();
        }

        void SelectChat(ComboBoxItem item)
        {
            Stop();
            StoreDraft();
            ResetChat();
            chat = item.DataContext as string;
            thread = item.Tag as string;
            if (thread == null) {
                chat = null;
                restored = true;
                RestoreDraft();
                status.Text = "Ready";
                Update();
                return;
            }
            History(0);
        }

        void History(int offset)
        {
            status.Text = "Restoring saved turns…";
            Request(new { op = "history", repo, key, conversation = chat, expected = thread, offset }, "history", delegate(Map data) {
                if (Bridge.Text(data, "thread") != thread) { status.Text = "Chat changed. Open the checkout again."; return; }
                foreach (object turn in Items(data, "turns"))
                    Accept(Bridge.Text(turn, "question"), Bridge.Text(turn, "answer"), Bridge.Get(turn, "grill"));
                object next = Bridge.Get(data, "next");
                if (next != null) History(Convert.ToInt32(next));
                else { restored = true; RestoreDraft(); log.ScrollToEnd(); }
            });
        }

        void Delete()
        {
            string detail = owners[chat] == "codex" ? "The Codex session remains on disk." : "This removes the local transcript.";
            if (MessageBox.Show(host, "Delete “" + chat + "”? " + detail, "Flow Ask", MessageBoxButton.YesNo,
                MessageBoxImage.Warning, MessageBoxResult.No) != MessageBoxResult.Yes) return;
            Request(new { op = "delete", repo, key, conversation = chat, expected = thread }, "deleted", delegate {
                draft.Clear();
                drafts.Remove(Tuple.Create(key, thread));
                Open();
            });
        }

        void SubmitDraft()
        {
            Ask(wrapPrepared ? "wrap" : null);
        }

        void Revisit()
        {
            int i = decisions.SelectedIndex;
            if (i < 0) { status.Text = "Choose a previous answer first."; return; }
            if (draft.Text.Length > 0) { status.Text = "Clear your draft first."; return; }
            draft.Text = answers[i].Value;
            status.Text = "Sending replaces this decision and reopens later choices.";
            draft.Focus();
        }

        void Ask(string action)
        {
            if (busy || trust.IsChecked != true || !restored || project.Text.Trim() != repo ||
                String.IsNullOrEmpty(provider) || (chat != null && owners[chat] != provider)) {
                status.Text = "Review your provider and trust this checkout before sending.";
                return;
            }
            string text = action == "wrap" ? "Wrap up" : draft.Text.Trim();
            string id = chat ?? (name.Text.Trim() == "" ? null : name.Text.Trim());
            if (annotation != null && (automatic || id == null || provider != "codex" || grill.IsChecked == true)) {
                status.Text = "Remove the attachment or send manually in a named Codex chat.";
                return;
            }
            if (chat == null && id != null && owners.ContainsKey(id)) {
                Disarm();
                status.Text = "Select the saved chat to continue or use a new name.";
                return;
            }
            if (text.Length == 0 || (id == null && grill.IsChecked == true)) {
                Disarm();
                status.Text = "Enter a question and a chat name for Grill me.";
                return;
            }
            Map step = null;
            if (grill.IsChecked == true) {
                int i = decisions.SelectedIndex;
                action = action ?? (prompt == null ? "start" : i >= 0 ? "revise" : clarify.IsChecked == true ? "clarify" : "reply");
                step = new Map { { "action", action } };
                if (action == "revise") { step["index"] = i; step["question"] = answers[i].Key; }
                if (action == "reply" || action == "clarify") step["question"] = prompt;
            }
            if (!automatic) trust.IsChecked = false;
            StopPlayback();
            status.Text = "Asking " + provider + "…";
            pendingQuestion = QuestionBubble(text);
            log.Document.Blocks.Add(pendingQuestion);
            Request(new { op = "ask", repo, key, conversation = id, expected = thread, provider, text,
                          localChat = id != null && provider != "codex", trust = true, progress = true,
                          streamSpeech = true, grill = step, annotation }, "answer", delegate(Map result) {
                annotation = null;
                if (id != null) {
                    string returned = Bridge.Text(result, "thread");
                    if (String.IsNullOrEmpty(returned) || (provider == "codex" && thread != null && returned != thread)) {
                        Disarm();
                        status.Text = "The conversation changed. Reopen the checkout to check the saved reply.";
                        restored = false;
                        return;
                    }
                    if (chat == null) {
                        // Previous one-off questions are not part of the new linked thread.
                        log.Document.Blocks.Clear();
                        turns = 0;
                        changing = true;
                        chat = id;
                        thread = returned;
                        AddChat(chat, provider, thread, text.Substring(0, Math.Min(text.Length, 64)));
                        chats.SelectedIndex = chats.Items.Count - 1;
                        changing = false;
                    } else {
                        // Local transcripts rotate their optimistic concurrency token after every turn.
                        thread = returned;
                        ((ComboBoxItem)chats.SelectedItem).Tag = returned;
                    }
                }
                internalDraft = true;
                draft.Clear();
                internalDraft = false;
                Accept(text, Bridge.Text(result, "text"), step);
                log.ScrollToEnd();
                if (automatic || voiceChat.IsChecked == true || aloud.IsChecked == true) Speak(automatic || voiceChat.IsChecked == true);
            });
        }

        static string Card(string text, out string question)
        {
            question = null;
            if (text.Length > 65536) return text;
            string json = text.Trim();
            if (json.StartsWith("```") && json.EndsWith("```") && json.IndexOf('\n') >= 0)
                json = json.Substring(0, json.Length - 3).Substring(json.IndexOf('\n') + 1);
            if (!json.StartsWith("{")) return text;
            try {
                var card = new JavaScriptSerializer { RecursionLimit = 8 }.DeserializeObject(json);
                string q = Bridge.Text(card, "question"), recommendation = Bridge.Text(card, "recommendation");
                if (String.IsNullOrWhiteSpace(q) || String.IsNullOrWhiteSpace(recommendation) ||
                    q.Any(Char.IsControl) || recommendation.Any(Char.IsControl) ||
                    System.Text.Encoding.UTF8.GetByteCount(q) > 16384) return text;
                question = q;
                string output = "## " + q + "\n" + recommendation;
                foreach (string choice in Items(card, "choices").OfType<string>().Take(3)) output += "\n- " + choice;
                return output + "\n" + Bridge.Text(card, "why");
            } catch (ArgumentException) { return text; }
              catch (InvalidOperationException) { return text; }
        }

        void Accept(string question, string answer, object step)
        {
            string action = step == null ? "" : Bridge.Text(step, "action");
            clarify.IsChecked = false;
            decisions.SelectedIndex = -1;
            grill.IsChecked = action != "" && action != "wrap";
            if (action == "start") { answers.Clear(); decisions.Items.Clear(); }
            if (action == "revise") {
                int i = Convert.ToInt32(Bridge.Get(step, "index"));
                if (i >= 0 && i < answers.Count) {
                    answers.RemoveRange(i, answers.Count - i);
                    while (decisions.Items.Count > i) decisions.Items.RemoveAt(i);
                }
            }
            if (action == "reply" || action == "revise") {
                string previous = Bridge.Text(step, "question");
                answers.Add(new KeyValuePair<string,string>(previous, question));
                decisions.Items.Add(new ComboBoxItem { Content = previous, ToolTip = question });
            }
            if (action == "wrap") prompt = null;
            if (grill.IsChecked == true) {
                string q;
                answer = Card(answer, out q);
                if (q != null || action != "clarify") prompt = q ?? answer.Substring(0, Math.Min(answer.Length, 4096));
            }
            lastReply = FormattedReply.Render(answer);
            spoken = lastReply.Speech;
            log.Document.Blocks.Add(QuestionBubble(question));
            AddReplyHeading(lastReply, answer, action == "wrap");
            log.Document.Blocks.Add(lastReply.Content);
            turns++;
            UpdateConversationLayout();
        }

        void ResetPlayback()
        {
            if (playingReply != null) playingReply.Highlight(-1);
            playingReply = null;
            paused = pause.IsEnabled = false;
            pause.Content = "Pause";
            UpdatePlaybackLayout();
        }

        void StopPlayback(Action afterRelease = null)
        {
            int token = ++playbackGeneration;
            var speech = interruptibleSpeech;
            if (speech == null && pause.IsEnabled) Voice.Stop();
            ResetPlayback();
            if (speech == null) {
                if (afterRelease != null) afterRelease();
                return;
            }
            speech.Cancel(delegate {
                if (interruptibleSpeech == speech) interruptibleSpeech = null;
                if (token == playbackGeneration && afterRelease != null) afterRelease();
            });
        }

        void EndSpeech()
        {
            StopPlayback();
            Disarm();
        }

        void Speak(bool loop, FormattedReply reply = null)
        {
            StopPlayback(delegate { StartPlayback(loop, reply ?? lastReply); });
        }

        void StartPlayback(bool loop, FormattedReply reading)
        {
            if (reading == null || String.IsNullOrEmpty(reading.Speech)) { Disarm(); return; }
            int token = generation;
            int playbackToken = playbackGeneration;
            Func<bool> currentPlayback = delegate { return token == generation && playbackToken == playbackGeneration; };
            if (automatic) {
                Func<bool> allowed = delegate { return currentPlayback() && HandsActive(); };
                if (!allowed()) { Disarm(); return; }
                playingReply = reading;
                pause.IsEnabled = true;
                UpdatePlaybackLayout();
                status.Text = "Hands-free · Reading reply…";
                interruptibleSpeech = new InterruptibleSpeech(reading.Speech, allowed,
                    delegate(string message) { if (allowed()) status.Text = message; },
                    delegate(bool interrupted) {
                        if (!currentPlayback()) return;
                        interruptibleSpeech = null;
                        ResetPlayback();
                        if (allowed()) Record(!interrupted);
                        else Disarm();
                    },
                    delegate(string error) {
                        if (!currentPlayback()) return;
                        interruptibleSpeech = null;
                        ResetPlayback();
                        Disarm();
                        status.Text = error;
                    },
                    delegate(int position) { if (allowed()) reading.Highlight(position); });
                interruptibleSpeech.Start();
                return;
            }
            playingReply = reading;
            pause.IsEnabled = true;
            UpdatePlaybackLayout();
            Voice.Speak(reading.Speech, delegate {
                if (!currentPlayback()) return;
                ResetPlayback();
                if (loop && voiceChat.IsChecked == true && Active()) Record(true);
                else Disarm();
            }, delegate(int position) { if (currentPlayback()) reading.Highlight(position); });
        }

        bool HandsActive()
        {
            return automatic && Active() && trust.IsChecked == true && draft.Text.Length == 0;
        }

        void StartHands()
        {
            voiceMenu.IsOpen = false;
            string message = "Flow will listen and send spoken questions to " + provider + " after a 4-second preview. " +
                "During replies, Flow uses your microphone to detect when you speak. Speaking stops playback. " +
                "After you pause, Flow starts a fresh recording for your follow-up. Cancel or switch windows to stop.\n\n" + notice.Text +
                "\n\nTrusted checkout: " + repo;
            if (MessageBox.Show(host, message, "Start hands-free conversation?", MessageBoxButton.YesNo,
                MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes || !Active()) return;
            automatic = true;
            Record();
        }

        void Record(bool afterPlayback = false)
        {
            if (listening) {
                listening = false;
                current.Finish();
                status.Text = "Transcribing…";
                Update();
                return;
            }
            timer.Stop();
            afterPlayback |= pause.IsEnabled && (automatic || voiceChat.IsChecked == true);
            bool wasAutomatic = automatic;
            StopPlayback(delegate {
                if (Active() && (!wasAutomatic || (automatic && trust.IsChecked == true))) StartRecording(afterPlayback);
            });
        }

        void StartRecording(bool afterPlayback)
        {
            busy = listening = true;
            status.Text = automatic ? "Hands-free · Listening…" : "Listening… Finish to review your question.";
            Update();
            int token = ++generation;
            current = Voice.Record(automatic || voiceChat.IsChecked == true, delegate(string text) {
                if (token != generation) return;
                busy = listening = false;
                current = null;
                if (String.IsNullOrWhiteSpace(text) || !Active()) {
                    Disarm();
                    status.Text = "No speech detected. Try again.";
                    return;
                }
                string command = text.Trim().TrimEnd('.', '!', '?').ToLowerInvariant();
                if (automatic && (command == "stop" || command == "cancel" || command == "finish")) {
                    Stop();
                    return;
                }
                internalDraft = true;
                draft.Text += (draft.Text.Length == 0 ? "" : " ") + text.Trim();
                draft.CaretIndex = draft.Text.Length;
                internalDraft = false;
                if (automatic) {
                    remaining = 4;
                    status.Text = "Sending in 4 seconds. Edit or cancel to keep draft.";
                    timer.Start();
                } else status.Text = "Review your question before sending.";
                Update();
            }, delegate(string error) {
                if (token != generation) return;
                current = null;
                busy = listening = false;
                Disarm();
                status.Text = error;
            }, afterPlayback);
        }
    }
}
