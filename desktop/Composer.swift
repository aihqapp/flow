import SwiftUI

struct Composer: View {
    @ObservedObject var model: VoiceModel
    let listening: Bool
    let holding: Bool
    @FocusState private var focused: Bool
    private final class VoiceOptions: ObservableObject { @Published var shown = false }
    @StateObject private var voiceOptions = VoiceOptions()

    private var ask: Bool { model.mode == .ask }
    private var planning: Bool { !ask && model.options.usesPlan }
    private var acceptsCommand: Bool { planning ? model.canCompose : model.ready }
    private var commandHint: String {
        if model.options.browser { return "Open a website or describe a browser task…" }
        if planning && model.autoTargets { return "Name an app or describe your task…" }
        if planning && model.target?.isPractice != true { return "Describe what you want Flow to do…" }
        return "Click Blue, then click Green…"
    }
    private var reading: Bool { model.speakingID != nil }
    private var offersLocalChat: Bool {
        ask && model.conversation == nil && model.askProvider?.supportsThreads == false
    }
    private var questionHint: String {
        if model.grilling {
            if model.grillRevision != nil { return "Type or dictate a revised answer…" }
            if model.grillPrompt != nil { return "Choose a reply, type or dictate your answer…" }
            if model.grillStarted && model.turns.last?.isGrillPlan != true { return "Type or dictate a follow-up…" }
            return "Describe your idea…"
        }
        return model.askProvider.map { "Ask " + $0.label + " a question or request a change…" }
            ?? "Type or dictate a question…"
    }
    private var recording: Bool { model.phase == .recording }
    private var voiceProvider: String { model.askProvider?.label ?? "the selected CLI" }
    private var canStartVoice: Bool {
        model.ready && model.canSendQuestion && model.continuingChat && !listening
    }
    private var endVoiceLabel: String { model.handsFree ? "End hands-free" : "End voice chat" }

    var body: some View {
        VStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 14) {
                if ask && (model.voiceChat || reading) && !model.autoSendPending && (model.idle || model.phase == .asking) {
                    voiceStatus
                }
                if ask && model.autoSendPending {
                    pendingSpeech
                } else if model.idle {
                    if ask { AnnotateDraft(model: model) }
                    TextField(ask ? questionHint : commandHint,
                              text: $model.draft, axis: .vertical)
                        .font(.system(size: 15)).textFieldStyle(.plain)
                        .lineLimit(2...5).focused($focused)
                        .disabled(!acceptsCommand).accessibilityLabel(ask ? (model.grilling ? questionHint : "Question") : "Command")
                    if offersLocalChat {
                        Toggle("Save chat on this Mac", isOn: Binding(get: { model.saveLocally }, set: model.setSaveLocally))
                            .toggleStyle(.checkbox).font(.callout)
                            .disabled(!model.ready || model.voiceChat || model.grilling)
                            .help("Keep this chat on this Mac and send recent messages to the same CLI with follow-ups.")
                    }
                    HStack(spacing: 9) {
                        if !planning || !listening {
                            recordButton
                                .keyboardShortcut("r", modifiers: [.command, .shift])
                                .disabled(!acceptsCommand || listening)
                        }
                        if ask && !model.voiceChat && !reading { voiceButton }
                        if model.canClarify && !model.text.isEmpty {
                            Button(action: model.toggleClarification) {
                                Label(model.grillClarifying ? "Clarification" : "Answer",
                                      systemImage: model.grillClarifying ? "questionmark.bubble" : "checkmark.bubble")
                            }.buttonStyle(.plain).foregroundStyle(Color.violet)
                                .help(model.grillClarifying ? "Ask about this question without recording a decision. Click to answer instead." :
                                        "Click to ask a question without recording a decision.")
                        }
                        if !model.draft.isEmpty {
                            Button("Clear") { model.draft = "" }.buttonStyle(.plain).foregroundStyle(Color.muted)
                        }
                        Spacer(minLength: 0)
                        if !planning || !model.text.isEmpty {
                            Button(action: model.submit) {
                                Label(ask ? sendLabel : taskLabel, systemImage: ask ? "arrow.up" : planning ? "arrow.right" : "scope")
                            }.buttonStyle(ActionStyle(main: !model.text.isEmpty)).keyboardShortcut(.return, modifiers: .command)
                                .layoutPriority(1)
                                .disabled(!acceptsCommand || model.text.isEmpty || holding || (reading && !model.paused) || (ask && !model.canSendQuestion))
                        }
                    }
                } else if model.phase == .asking {
                    askProgress
                } else {
                    progress
                }
            }
            .padding(16).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.paper, in: RoundedRectangle(cornerRadius: 18))
            .overlay(RoundedRectangle(cornerRadius: 18)
                .stroke(focused || !model.idle ? Color.violet.opacity(0.65) : Color.hairline, lineWidth: 1.2))
            .shadow(color: .black.opacity(0.055), radius: 10, y: 4)
            if model.phase != .asking {
                Text(footer).font(.system(size: 12)).foregroundStyle(Color.muted)
                    .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var voiceButton: some View {
        Button { voiceOptions.shown = true } label: {
            ViewThatFits(in: .horizontal) {
                Label("Voice chat", systemImage: "waveform").fixedSize()
                Image(systemName: "waveform")
            }
            .font(.system(size: 13, weight: .medium)).foregroundStyle(Color.violet)
            .padding(.horizontal, 10).frame(height: 32)
            .background(model.readAnswers ? Color.wash : Color.rail, in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(.plain).accessibilityLabel("Voice chat")
        .help(model.readAnswers ? "Voice chat · Reading new answers aloud" : "Voice chat and spoken answers")
        .popover(isPresented: $voiceOptions.shown, arrowEdge: .top) {
            VStack(alignment: .leading, spacing: 12) {
                Label("Voice chat", systemImage: "waveform").font(.headline)
                if model.project == nil {
                    Text("Choose a project to start voice chat.").foregroundStyle(Color.violet)
                } else if offersLocalChat && !model.continuingChat {
                    Text("Select “Save chat on this Mac” to use voice chat with this CLI.")
                        .foregroundStyle(Color.violet)
                }
                Text(model.text.isEmpty
                     ? "Speak when the mic turns on. Review each draft and press Send."
                     : "Send your draft to begin. Review each spoken reply before sending.")
                Text(model.grilling
                     ? "Flow reads each question and recommendation, then listens."
                     : "Flow reads each answer aloud, then listens again.")
                Button("Start voice chat") {
                    voiceOptions.shown = false
                    model.startVoiceChat()
                }
                .buttonStyle(ActionStyle(main: !model.handsFreeLab))
                .disabled(!canStartVoice)
                if model.handsFreeLab {
                    Divider()
                    Label("Hands-free", systemImage: "waveform.circle.fill")
                        .font(.headline).foregroundStyle(Color.violet)
                    if model.pendingAnnotation != nil || model.annotation != nil {
                        Text("Finish reviewing your annotation before starting hands-free.")
                    } else {
                        if !model.text.isEmpty { Text("Your current draft waits for Send.") }
                        Text("Speak to interrupt. When you finish talking, Flow automatically sends your words to \(voiceProvider).")
                        Text("Nearby voices may be sent too. The CLI can run commands and edit files if its permissions allow.")
                            .foregroundStyle(Color.muted)
                        Button("Start hands-free") {
                            voiceOptions.shown = false
                            model.startHandsFree()
                        }
                        .buttonStyle(ActionStyle(main: true))
                        .disabled(!canStartVoice)
                    }
                }
                Divider()
                Toggle("Read new answers aloud", isOn: Binding(get: { model.readAnswers }, set: model.setReadAnswers))
                    .toggleStyle(.switch)
                Text("Outside voice chat, Flow can read answers without turning on the mic.")
                    .foregroundStyle(Color.muted)
                Toggle("Stream spoken replies", isOn: Binding(get: { model.streamReplies }, set: model.setStreamReplies))
                    .toggleStyle(.switch)
                Text("With supported CLIs, start reading before the answer is final. Hands-free waits for the full answer.")
                    .foregroundStyle(Color.muted)
            }
            .font(.callout).fixedSize(horizontal: false, vertical: true).frame(width: model.handsFreeLab ? 304 : 278).padding(16)
        }
    }

    private var pendingSpeech: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label("Sending to \(voiceProvider) shortly", systemImage: "waveform")
                    .font(.callout.weight(.medium)).foregroundStyle(Color.violet)
                Spacer(minLength: 0)
                Button("Cancel send", action: model.cancelAutoSend)
                    .buttonStyle(ActionStyle()).keyboardShortcut(.cancelAction).fixedSize()
                    .help("Keep the draft and end hands-free (Esc)")
            }
            Text(verbatim: model.draft).font(.system(size: 15)).lineLimit(5)
        }
    }

    private var voiceStatus: some View {
        HStack(spacing: 10) {
            if reading && model.phase == .asking {
                Label("Reading as the answer arrives", systemImage: "speaker.wave.2.fill")
                    .foregroundStyle(Color.violet)
                Spacer(minLength: 0)
            } else if reading {
                Label(model.paused ? "Paused" : "Reading",
                      systemImage: model.paused ? "pause.circle.fill" : "speaker.wave.2.fill")
                    .foregroundStyle(Color.violet)
                if model.monitoring {
                    Label("Mic on", systemImage: "mic.fill").foregroundStyle(.green)
                        .help("Speak to interrupt or say “Pause reading”.")
                } else if model.handsFree && (!model.paused || model.micStarting) {
                    Label(model.micStarting ? "Starting mic" : "Mic off", systemImage: model.micStarting ? "mic" : "mic.slash")
                        .help("Choose Reply to record a draft for review.")
                }
                Spacer(minLength: 0)
                Button(action: model.repeatSentence) {
                    Image(systemName: "gobackward")
                }.accessibilityLabel("Repeat sentence").help("Replay this sentence and continue reading")
                Button(action: model.toggleReading) {
                    Label(model.paused ? "Resume" : "Pause", systemImage: model.paused ? "play.fill" : "pause.fill")
                }.help(model.paused ? "Continue reading" : "Pause reading and turn off the mic")
            } else {
                Label(voiceHint, systemImage: "waveform")
                    .foregroundStyle(Color.violet).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            Button(action: model.endVoiceChat) {
                Label(model.voiceChat ? endVoiceLabel : "Stop reading", systemImage: "stop.fill")
            }.help(model.phase == .asking ? "Stop reading and let the current request finish" : "Stop playback and turn off the microphone")
        }.font(.callout)
    }

    private var voiceHint: String {
        if model.needsVoiceRetry { return "No speech detected. Click the microphone to try again." }
        if model.handsFree {
            return model.phase == .asking ? "Hands-free · Mic off" : "Hands-free · Review your draft before sending."
        }
        return model.phase == .asking ? "Voice chat" : "Voice chat · Review your draft before sending."
    }

    @ViewBuilder private var recordButton: some View {
        if ask {
            Button(action: model.record) {
                HStack(spacing: 5) {
                    Image(systemName: "mic.fill").font(.system(size: 16))
                    if reading { Text("Reply").font(.callout.weight(.medium)) }
                }
                    .foregroundStyle(Color.violet)
                    .frame(minWidth: 32, minHeight: 32).padding(.horizontal, reading ? 9 : 0).background(Color.violet.opacity(0.12), in: Capsule())
                    .contentShape(Rectangle())
            }.buttonStyle(.plain).accessibilityLabel(reading ? "Reply" : "Dictate a question")
                .help(reading ? "Pause and dictate a reply for review (⇧⌘R)" : "Dictate a question (⇧⌘R)")
        } else {
            Button(action: model.record) {
                Label(planning ? "Speak" : "Record", systemImage: "mic.fill")
            }.buttonStyle(ActionStyle(main: model.text.isEmpty))
                .help(planning ? "Speak a command. Pause to prepare it for approval (⇧⌘R)." : "Record with Flow (⇧⌘R)")
        }
    }

    private var askProgress: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 12) {
                ProgressView().controlSize(.small).accessibilityHidden(true)
                Text(model.askStatus ?? model.phase.label).font(.system(size: 14, weight: .medium))
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                TimelineView(.periodic(from: model.started, by: 1)) { context in
                    let elapsed = model.elapsed(at: context.date)
                    Text(elapsed).monospacedDigit().foregroundStyle(Color.muted)
                        .accessibilityLabel("Elapsed time").accessibilityValue(elapsed)
                }.fixedSize()
                Button("Cancel", action: model.cancel).keyboardShortcut(.cancelAction).buttonStyle(ActionStyle())
                    .fixedSize().help("Stop this request and keep your draft")
            }
            if let activity = model.askActivity {
                let completed = Text("\(activity.actionCount) completed").fontWeight(.medium)
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.violet).accessibilityHidden(true)
                    Text("\(completed)  ·  \(Text(activity.breakdown).foregroundColor(Color.muted))")
                        .fixedSize(horizontal: false, vertical: true)
                }.font(.system(size: 13)).monospacedDigit()
            }
            Text("Cancel keeps your draft. It can’t undo changes already made.")
                .font(.caption).foregroundStyle(Color.muted)
        }
    }

    private var sendLabel: String {
        model.askProvider.map { "Send to " + $0.label } ?? "Send"
    }

    private var taskLabel: String {
        planning || model.computerMode == .tasks ? "Review task" : "Review steps"
    }

    private var footer: String {
        if ask && model.autoSendPending {
            return model.monitoring
                ? "Mic on · Keep talking to add more, or press Esc to keep the draft and end hands-free."
                : "Press Esc to keep the draft and end hands-free."
        }
        if ask && model.handsFree && (model.monitoring || !model.idle) {
            return "Hands-free sends your speech to \(voiceProvider) automatically."
        }
        if ask && recording && model.voiceChat {
            return "Pause to finish recording, then review your draft before sending."
        }
        if recording && !planning { return "Flow is recording. Finish within 90 seconds or cancel to discard." }
        if model.phase == .pressing { return "Stopping cannot undo a press already sent." }
        if ask {
            if model.pendingAnnotation != nil { return "Choose a project and a Codex conversation, then attach the image. Nothing has been sent." }
            if model.project == nil { return "Review your draft before sending." }
            if model.needsProviderSwitch {
                return "Switch back to \(model.askProvider?.label ?? "the original CLI") in General to continue this saved chat."
            }
            guard let provider = model.askProvider, model.canSendQuestion else {
                return "Ask is unavailable. Check the AI provider in General or choose another CLI for a new question."
            }
            let access = "\(provider.label) can run commands and edit files if its permissions allow."
            if model.annotation != nil { return "Sending shares your image and draft with Codex and saves this chat. \(access)" }
            if model.localConversation || (offersLocalChat && model.saveLocally) {
                return "Flow saves this chat on your Mac and includes recent messages with follow-ups. \(access)"
            }
            if !provider.supportsThreads {
                return "Each request is separate. The CLI may keep its own history. \(access)"
            }
            if model.conversation != nil && provider.id != model.defaultProvider?.id {
                return "This chat stays with \(provider.label). Start a new chat to use your default CLI. \(access)"
            }
            return "\(access) Sending saves this chat."
        }
        if model.options.usesPlan {
            let review = model.reviewMode == .plan ? "Approve routine steps once" : "Approve each action"
            let route: String
            if model.computerMode == .buttons {
                route = "Local only"
            } else if model.automaticTextPlanning {
                route = "Automatic text sharing · " + model.options.reviewLabel
            } else {
                let setup = model.options.validProvider ? "" : " in Task tools"
                route = "Local first · " + model.options.plannerLabel + setup
            }
            return route + " · " + review
        }
        if model.computerMode == .tasks { return "You’ll review the task before Flow starts." }
        return "Only a separate approval can press each button."
    }

    @ViewBuilder private var progress: some View {
        HStack(spacing: 12) {
            if recording {
                Circle().fill(Color.red).frame(width: 11, height: 11)
            } else { ProgressView().controlSize(.small) }
            Text(model.phase == .transcribing && model.checkingSpeech ? "Checking speech · Mic on" : model.phase.label)
                .font(.system(size: 16, weight: .semibold))
            if recording { Text(model.started, style: .timer).monospacedDigit().foregroundStyle(Color.muted) }
            Spacer()
        }.frame(minHeight: 36)
        if model.phase == .inspecting {
            Text(model.text).foregroundStyle(Color.muted).lineLimit(3)
        }
        HStack {
            if ask && model.voiceChat {
                Button(endVoiceLabel, action: model.endVoiceChat).keyboardShortcut(.cancelAction).buttonStyle(ActionStyle())
            } else {
                Button("Cancel", action: model.cancel).keyboardShortcut(.cancelAction).buttonStyle(ActionStyle())
            }
            Spacer()
            if recording {
                Button(action: model.finish) {
                    Label(planning ? "Finish now" : "Finish recording", systemImage: "stop.fill")
                }.buttonStyle(ActionStyle(main: !planning)).keyboardShortcut("r", modifiers: [.command, .shift])
            }
        }
    }
}
