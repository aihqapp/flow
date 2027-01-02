import AppKit
import Combine

// The planner, the user's words, screen labels and even failure text can
// contain private data. Only these local phrases may reach speech synthesis.
@MainActor
enum ComputerReply {
    static func result(_ task: FlowTask) -> String? {
        if task.cleanupWarning != nil || task.outcome == "uncertain" {
            return "I couldn't verify the last action. Check the app before continuing."
        }
        switch task.stage {
        case .working, .review, .stopping: return nil
        case .paused: return "Paused. What should I do next?"
        case .question: return "Which option do you mean? See the choices on screen."
        case .approval:
            switch task.plan?.review?.kind {
            case .sensitive: return "This needs your confirmation on screen."
            case .share: return "Please review what to share before I continue."
            default: return "Please review the proposed action on screen."
            }
        case .failed:
            if task.outcome == "cancelled" || task.outcome == "denied" { return "I've stopped." }
            return failure(task.status)
        case .finished:
            guard task.afterLaunch == nil else { return nil }
            if task.outcome == "sent" { return "I sent the action. Please check the result." }
            guard task.outcome == "verified", !task.receipts.isEmpty,
                  task.receipts.allSatisfy({ ["verified", "satisfied"].contains($0.outcome) }) else {
                return "Please check the result in the app."
            }
            // Verification can be more specific than the operation (for
            // example, activating a button that clears the current value).
            // Never pass through arbitrary terminal text from the helper.
            if let value = task.verifiedNumber { return "The result is \(value)." }
            if let state = task.verifiedSwitch, state == "on" || state == "off" { return "The setting is \(state)." }
            switch task.status {
            case "Value cleared.": return "The value is cleared."
            case "Window maximized.": return "The window is maximized."
            case "An empty editor is focused.": return "An empty editor is ready."
            case "Scrolled down.": return "I scrolled down."
            case "Scrolled up.": return "I scrolled up."
            case "The pointer is on the control.", "The context menu is open.", "Text selected.",
                 "All text selected.", "The cursor is at the beginning.", "The cursor is at the end.",
                 "Slider position verified.": return task.status
            default: break
            }
            if task.recentGuidance != nil { return "I found it." }
            guard task.receipts.count == 1, let row = task.plan?.reviewed[1] else {
                return "I verified the result."
            }
            switch row.operation {
            case "maximize": return "The window is maximized."
            case "clear", "clear_value": return "The value is cleared."
            case "open_app": return "The app is open."
            default: return "I verified the result."
            }
        }
    }

    static func failure(_ error: String) -> String {
        if error.contains("Unlock your Mac") { return "Unlock your Mac to continue." }
        if error.contains("Check the last action") { return "Please check the last result in the app before continuing." }
        if error.contains("one unique visible control") { return "Which visible control should I point to?" }
        if error.contains("single visible numeric display") { return "I couldn't find a single numeric display." }
        if error.contains("one clear control") { return "I couldn't match the clear control to the displayed value." }
        if error.contains("keypad") || error.contains("required key") { return "I couldn't identify the keys on this keypad." }
        if error.contains("Controller request failed") { return "I couldn't inspect that window. Check Flow’s access to it." }
        if error.contains("reference") || error.contains("control changed") || error.contains("Target changed during review") {
            return "That control changed. Please name it again."
        }
        if error.contains("required Accessibility attribute") {
            return "The app didn't provide enough control information for me to check this safely."
        }
        if error.contains("Accessibility frame") {
            return "I couldn't match the visible window to its controls."
        }
        if error.localizedCaseInsensitiveContains("no match") || error.contains("couldn't find") {
            return "I couldn't find a matching control in this window."
        }
        if error.contains("Accessibility") {
            return "Check Flow Voice in Accessibility under Privacy and Security."
        }
        if error.contains("Screen Recording") { return "Check Screen Recording access for Flow Voice." }
        if error.contains("Privacy Shield") { return "Privacy Shield blocked this window." }
        if error.contains("unobstructed window") { return "I couldn't match the visible window. Bring it to the front." }
        if error.localizedCaseInsensitiveContains("ambiguous") { return "Which of the matching controls do you mean?" }
        if error.localizedCaseInsensitiveContains("provider") { return "Check the selected AI provider in Flow." }
        if error.contains("window") { return "Bring the intended window forward and try again." }
        if error.contains("Name the control") { return "Which control do you mean?" }
        if error.contains("Which app") || error.contains("name it in your request") {
            return "Which app should I use?"
        }
        if error.contains("confirmation button") { return "Please use the confirmation button on screen." }
        if error.contains("Mac control is ready") { return "I'm ready. Please repeat your request." }
        return "I couldn't finish that. Check the message on screen."
    }
}

// A separate helper owns only our Hex lease. A task can be waiting for
// approval, working or paused while the user dictates a follow-up.
@MainActor
final class ContinuousListener: ObservableObject {
    enum State: String {
        case off = "Mic off"
        case starting = "Starting voice input…"
        case listening = "Listening"
        case speech = "Hearing speech"
        case transcribing = "Transcribing · wait to speak"
        case pausing = "Pausing…"
        case paused = "Mic paused"
    }

    @Published private(set) var state = State.off
    @Published private(set) var error = ""
    @Published var reply = ""
    var active: Bool { state != .off }
    var holding: Bool { state == .speech || state == .transcribing || state == .pausing }
    var recording: Bool { state == .listening || state == .speech }

    private let bridge: Bridge
    private let executable: URL?
    private var computerSpeaker: AskSpeaker?
    private weak var model: VoiceModel?
    private weak var utteranceTask: FlowTask?
    private var utteranceRevision: Int?
    private var utterancePrompt: UUID?
    private var indicator: NSStatusItem?

    init(executable: URL? = nil, speaker: AskSpeaker? = nil) {
        self.executable = executable
        self.computerSpeaker = speaker
        bridge = Bridge(executable: executable)
    }

    func start(_ model: VoiceModel) {
        guard !active, model.mode == .computer, model.computerMode == .tasks,
              model.idle || model.phase == .task else { return }
        self.model = model
        error = ""
        state = .starting
        if NSApp != nil {
            let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
            item.button?.target = self
            item.button?.action = #selector(stopAll)
            indicator = item
            updateIndicator()
        }
        if model.conversationActive {
            startConversationMic(model)
            return
        }
        bridge.start(["op": "listen"]) { [weak self] event in self?.receive(event) }
    }

    private var conversationMic: ComputerSpeech?
    var makeComputerSpeech: (URL?) -> ComputerSpeech = { ComputerSpeech(executable: $0) }
    private var speakingSession: UUID?
    private var sessionLifetime: AnyCancellable?
    private var echoUntil: ContinuousClock.Instant?
    private var playbackTail: Task<Void, Never>?
    private var outputToken: UUID?
    private var overlap = false
    private var playbackWords = Set<String>()
    private var playbackActive: Bool {
        computerSpeaker?.speakingID != nil || (echoUntil.map { .now < $0 } ?? false)
    }

    private static func words(_ phrase: String) -> Set<String> {
        Set(phrase.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init))
    }

    // Never strip a suspected echo prefix and execute the remainder.
    // Require independent sustained speech and a distinct whole utterance.
    static func distinctInterruption(_ text: String, playback: Set<String>) -> Bool {
        // An article alone is weak evidence of echo. Never count one as
        // independent evidence for an interruption either.
        let heard = words(text).subtracting(["a", "an", "the"])
        return !playback.isEmpty && heard.count >= 2 && heard.isDisjoint(with: playback)
    }

    private weak var lastSpokenTask: FlowTask?
    private var lastPrompt: UUID?
    private var lastStage: FlowTask.Stage?
    @Published var spokenReplies = true {
        didSet { if !spokenReplies { stopSpeaking() } }
    }

    private var canSpeak: Bool {
        guard let model, let speakingSession else { return false }
        return spokenReplies && conversationMic != nil && state == .listening &&
            model.conversationActive && model.conversationID == speakingSession
    }

    func stopSpeaking() {
        playbackTail?.cancel()
        playbackTail = nil
        outputToken = nil
        guard let computerSpeaker, computerSpeaker.speakingID != nil else { return }
        computerSpeaker.stop()
        echoUntil = .now + .milliseconds(800)
    }

    private func say(_ message: String) {
        guard canSpeak, let session = speakingSession else { return }
        let speaker = computerSpeaker ?? AskSpeaker()
        computerSpeaker = speaker
        let token = UUID()
        if !playbackActive {
            playbackWords.removeAll()
        }
        playbackWords.formUnion(Self.words(message))
        outputToken = token
        speaker.speak(message, id: token) { [weak self] played in
            guard let self, self.speakingSession == session, self.outputToken == token else { return }
            self.outputToken = nil
            // Include the detector's half-second pre-roll and a short echo tail.
            self.echoUntil = .now + .milliseconds(800)
            if played {
                // When the echo tail is quiet, remove the speaker's words
                // from idle pre-roll so a quick follow-up can start sooner.
                self.playbackTail?.cancel()
                self.playbackTail = Task { [weak self] in
                    do { try await Task.sleep(for: .milliseconds(240)) } catch { return }
                    guard let self, self.speakingSession == session, self.outputToken == nil,
                          self.conversationMic?.discardPlaybackTail() == true else { return }
                    self.echoUntil = nil
                }
            }
            if !played && self.state == .listening && self.spokenReplies && !self.overlap {
                self.error = "I couldn't play the reply. Check the Mac’s audio output."
            }
        }
    }

    func speakConversationReply() {
        guard let reply = model?.conversationReply else { return }
        say(reply)
    }

    func speakComputerResult(_ task: FlowTask, markVisible: Bool? = nil) {
        guard let model, model.task === task, model.conversationID == speakingSession else { return }
        guard let message = ComputerReply.result(task) else {
            stopSpeaking()
            return
        }
        guard canSpeak, lastSpokenTask !== task || lastPrompt != task.promptID || lastStage != task.stage else { return }
        lastSpokenTask = task
        lastPrompt = task.promptID
        lastStage = task.stage
        if (markVisible == true || task.mediaFolder != nil || task.exportFailed),
           let demo = task.demonstration, task.outcome == "verified" {
            say(demo)
        } else if markVisible == false, task.recentGuidance != nil,
                  task.guidance?.operation == "point" || task.plan?.reviewed[1]?.operation == "point" {
            say("I found the control, but I couldn't show the arrow.")
        } else {
            say(message)
        }
    }

    func speakComputerError() {
        guard let model, !model.error.isEmpty else { return }
        say(ComputerReply.failure(model.error))
    }

    private func startConversationMic(_ model: VoiceModel) {
        let mic = makeComputerSpeech(executable)
        conversationMic = mic
        let id = model.conversationID
        speakingSession = id
        sessionLifetime = model.$conversationActive.sink { [weak self] active in
            if !active { self?.stop() }
        }
        let opened = mic.start(device: model.handsFreeMicrophone, avoidBluetooth: model.avoidBluetooth) {
            [weak self, weak model, weak mic] event in
            guard let self, let model, let mic, self.conversationMic === mic else { return }
            guard model.conversationActive, model.conversationID == id else { return self.stop() }
            self.receiveConversation(event, model: model)
        }
        if !opened {
            error = "Microphone unavailable. Check microphone access or type a request."
            stop()
        }
    }

    // Speech can revoke an action, never supply a risk confirmation.
    private var heardDuringTask = false
    private var onsetFocus = Targets.SpeechFocus.unavailable
    private var onsetInput: [UInt32]?
    private var focusWatch: Task<Void, Never>?

    // Remember temporary focus changes too. An app switching away and
    // back during speech must not silently inherit an implicit command.
    private func watchFocus(_ model: VoiceModel) {
        focusWatch?.cancel()
        guard case let .window(app, id) = onsetFocus else { return }
        focusWatch = Task { [weak self, weak model] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .milliseconds(100)) } catch { return }
                guard let self, let model, model.conversationActive else { return }
                if model.targets.foreground() != app || model.targets.windows(for: app).first?.id != id {
                    self.onsetFocus = .unavailable
                    return
                }
            }
        }
    }
    func receiveConversation(_ event: ComputerSpeech.Event, model: VoiceModel) {
        guard model.conversationActive else { return }
        defer { updateIndicator() }
        switch event {
        case .ready:
            state = .listening
        case .activity:
            onsetInput = VoiceModel.takeoverStamp()
            // Freeze the playback boundary before stopping the speaker.
            overlap = playbackActive
            stopSpeaking()
            model.interruptComputerTurn()
            state = .speech
            heardDuringTask = model.task != nil
            utteranceTask = model.task
            utteranceRevision = model.task?.plan?.revision
            utterancePrompt = model.task?.promptID
            onsetFocus = model.options.browser || model.target?.isPractice == true
                ? .unavailable : model.targets.speechFocus()
            watchFocus(model)
        case .speech:
            state = .speech
        case .transcribing:
            state = .transcribing
        case .quiet:
            state = .listening
            // Noise can pause, but it never resumes a task.
            clearOnset()
            if let task = model.task, task.stage == .paused { speakComputerResult(task) }
        case .unavailable:
            model.interruptComputerTurn()
            error = "Voice input stopped. Check the microphone or type to continue."
            stop()
        case let .transcript(text):
            state = .listening
            defer { clearOnset() }
            if VoiceModel.sessionCommand(text) == .stop {
                model.endComputerConversation()
                stop()
                return
            }
            if let onsetInput, onsetInput != VoiceModel.takeoverStamp(),
               ![.pause, .cancel].contains(VoiceModel.sessionCommand(text)) {
                error = "You took over. I stopped the pending request."
                return
            }
            if overlap {
                let command = VoiceModel.sessionCommand(text)
                if command == .pause {
                    model.interruptComputerTurn()
                    return
                }
                // Cancellation still needs the normal stale-task checks
                // and must revoke queued work, even during playback.
                if command != .cancel {
                    guard command != .confirm, command != .resume,
                          conversationMic?.sustainedAfterCut == true,
                          Self.distinctInterruption(text, playback: playbackWords) else {
                        error = "I paused while speaking. Please repeat your request."
                        return
                    }
                }
            }
            if heardDuringTask {
                guard let previous = utteranceTask, model.task === previous,
                      previous.plan?.revision == utteranceRevision,
                      previous.promptID == utterancePrompt else { return }
            } else if model.task != nil { return }
            error = ""
            model.submitComputerTurn(text, speechFocus: onsetFocus)
            if let task = model.task, task.stage == .paused, VoiceModel.sessionCommand(text) == .pause {
                speakComputerResult(task)
            }
        }
    }

    private func clearOnset() {
        focusWatch?.cancel()
        focusWatch = nil
        onsetInput = nil
        overlap = false
        heardDuringTask = false
        utteranceTask = nil
        utteranceRevision = nil
        utterancePrompt = nil
        onsetFocus = .unavailable
    }

    private func updateIndicator() {
        indicator?.button?.title = "Flow · " + state.rawValue
        indicator?.button?.toolTip = "Stop listening and stop the current Flow task"
    }

    func stop() {
        sessionLifetime = nil
        speakingSession = nil
        stopSpeaking()
        echoUntil = nil
        playbackWords.removeAll()
        lastSpokenTask = nil
        lastPrompt = nil
        lastStage = nil
        conversationMic?.stop()
        conversationMic = nil
        clearOnset()
        bridge.cancel()
        utteranceTask = nil
        utteranceRevision = nil
        utterancePrompt = nil
        state = .off
        if let indicator { NSStatusBar.system.removeStatusItem(indicator) }
        indicator = nil
    }

    @objc func stopAll() {
        if model?.conversationActive == true { model?.endComputerConversation() }
        else { model?.task?.stop() }
        stop()
    }

    func pause() {
        guard recording || state == .transcribing else { return }
        state = .pausing
        updateIndicator()
        bridge.send(["op": "pause"])
    }

    func resume() {
        guard state == .paused else { return }
        state = .starting
        updateIndicator()
        bridge.send(["op": "resume"])
    }

    func finishTurn() {
        guard recording else { return }
        state = .transcribing
        updateIndicator()
        bridge.send(["op": "finish"])
    }

    // Only a manual, still-current review can route the displayed text.
    func submit(_ command: FlowTask.Command, _ id: UUID, _ text: String) {
        guard !holding, let task = model?.task, task.promptID == id, reply == text, FlowTask.accepts(text) else { return }
        guard task.plan?.interruptPending != true else { return }
        switch (command, task.stage) {
        case (.answer, .question), (.replan, .working), (.resume, .paused):
            task.respond(command, text: text, prompt: id)
            reply = ""
        default: break
        }
    }

    private func receive(_ event: DesktopEvent) {
        guard let model, model.mode == .computer, model.computerMode == .tasks else { return stop() }
        defer { updateIndicator() }
        switch event.event {
        case .recording:
            if state != .pausing { state = .listening }
        case .transcribing:
            if state != .pausing { state = .transcribing }
        case .paused: state = .paused
        case .progress:
            if event.token == "speech" {
                if let task = model.task, let plan = task.plan {
                    utteranceTask = task
                    utteranceRevision = plan.revision
                    // Revoke at onset, without waiting for transcription or a
                    // voice command. Even a silent turn requires fresh review.
                    task.respond(.pause, prompt: task.promptID)
                    utterancePrompt = task.promptID
                }
                if state == .listening { state = .speech }
                return
            }
            if event.token == "pauseTask", let task = model.task {
                task.respond(.pause, prompt: task.promptID)
            } else if state != .pausing, let text = event.text, !text.isEmpty {
                if let revision = utteranceRevision {
                    defer { utteranceRevision = nil; utteranceTask = nil; utterancePrompt = nil }
                    guard let task = model.task, task === utteranceTask,
                          task.promptID == utterancePrompt, task.plan?.revision == revision,
                          ![.finished, .failed, .stopping].contains(task.stage) else { return }
                }
                if let task = model.task, task.plan != nil, task.stage != .paused {
                    task.respond(.pause, prompt: task.promptID)
                }
                let existing = model.idle ? model.text : reply
                let combined = existing.isEmpty ? text : existing + " " + text
                guard FlowTask.accepts(combined) else {
                    error = "The draft is full. The last turn was skipped. Edit it before listening again."
                    return stop()
                }
                if model.idle { model.prepareSpeech(text) }
                else if model.phase == .task { reply = combined }
            }
            if state != .pausing { state = .starting }
        case .result:
            if event.token == "stopTask" { stopAll() } else { stop() }
        case .cancelled: stop()
        case .error:
            error = event.text ?? "Voice input failed."
            stop()
        default:
            error = "Unexpected listening response."
            stop()
        }
    }
}
