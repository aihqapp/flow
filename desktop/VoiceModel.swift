import AppKit
import Combine

enum Mode: String, CaseIterable {
    case ask = "Ask", computer = "Computer Use"
    var symbol: String { self == .ask ? "bubble.left.and.text.bubble.right" : "cursorarrow.click.2" }
}

enum ComputerMode: String, CaseIterable {
    case tasks = "Flow Tasks", buttons = "Buttons"
}

enum Phase {
    case idle, starting, recording, transcribing, asking, restoring, inspecting, reviewing, paused, pressing, task
    var label: String {
        switch self {
        case .idle: return ""
        case .starting: return "Starting voice input…"
        case .recording: return "Listening"
        case .transcribing: return "Transcribing…"
        case .restoring: return "Restoring conversation…"
        case .paused: return "Sequence paused"
        case .task: return "Flow task"
        case .asking: return "Preparing question…"
        case .inspecting: return "Checking the target…"
        case .reviewing: return "Review this press"
        case .pressing: return "Waiting for the app…"
        }
    }
}

struct Turn: Identifiable {
    let id: UUID
    let question: String
    let answer: String
    let provider: String
    let grill: GrillStep?
    let grillCard: GrillCard?
    let unreadableCard: Bool
    func passages(grillLab: Bool) -> [String] {
        guard grillLab, let grillCard else { return AskMarkdown.passages(answer) }
        return [grillCard.question, grillCard.recommendation].map { AskMarkdown.spokenText($0) }
    }
    var isGrillPlan: Bool { grill?.action == .wrap }
    var elapsed: String?
    var activity: AskActivity?

    init(question: String, answer: String, provider: String, grill: GrillStep? = nil,
         elapsed: String? = nil, activity: AskActivity? = nil, id: UUID = UUID()) {
        self.id = id
        self.question = question
        self.provider = provider
        self.grill = grill
        let expectsCard = grill != nil && grill?.action != .wrap
        grillCard = expectsCard ? GrillCard.parse(answer) : nil
        unreadableCard = expectsCard && grillCard == nil && GrillCard.looksStructured(answer)
        self.answer = unreadableCard
            ? "Flow couldn’t read this question from \(provider). Ask for another question or choose Wrap up."
            : grillCard?.markdown ?? answer
        self.elapsed = elapsed
        self.activity = activity
    }
}

extension AskActivity {
    var actionCount: String { total == 1 ? "1 action" : "\(total) actions" }

    var breakdown: String {
        let counts = self.counts
        return Kind.allCases.compactMap { kind -> String? in
            guard let count = counts[kind], count > 0 else { return nil }
            let noun: String
            switch kind {
            case .command: noun = count == 1 ? "command" : "commands"
            case .read: noun = count == 1 ? "read" : "reads"
            case .search: noun = count == 1 ? "search" : "searches"
            case .agent: noun = count == 1 ? "agent call" : "agent calls"
            case .tool: noun = count == 1 ? "tool call" : "tool calls"
            }
            return "\(count) \(noun)"
        }.joined(separator: " · ")
    }

    var reviewSubject: String {
        switch last {
        case .command: return "command output"
        case .read: return "what it read"
        case .search: return "search results"
        case .agent: return "an agent’s response"
        case .tool: return "tool results"
        }
    }
}

struct WindowWatch: Identifiable {
    enum State { case watching, matched, stopped, failed }

    let id = UUID()
    let app: String
    let condition: String
    var state = State.watching
    var status = "Starting…"
}

private struct Selection {
    let url: URL
    let identity: String
}

// Keep an image bound to the same reviewed project and thread as its draft.
// A fresh conversation has no thread until Send succeeds.
struct AskDestination: Hashable {
    let project: String
    let name: String?
    let thread: String?
}

private struct ReviewedQuestion: Equatable {
    let draft: String
    let project: URL
    let destination: AskDestination
    let provider: AIProvider
    let image: Data?
    let localChat: Bool
    let grill: GrillStep?
}

@MainActor
final class VoiceModel: ObservableObject {
    @Published private(set) var mode = Mode.ask
    @Published private(set) var phase = Phase.idle
    @Published private(set) var hexVersion: String?
    @Published private(set) var checking = false
    @Published private var workspace: Selection?
    var project: URL? { workspace?.url }
    @Published private(set) var loading = false
    @Published private(set) var names = [String]()
    @Published private(set) var conversation: String?
    @Published private(set) var turns = [Turn]()
    @Published private var helper: Selection?
    var controller: URL? { helper?.url }
    @Published private(set) var connecting = false
    @Published private(set) var target: TargetApp?
    @Published private(set) var needsTarget = false
    private struct TextGrant {
        let app: TargetApp
        let provider: String
        let cli: AIProvider?
    }
    @Published private var textGrant: TextGrant?
    @Published private(set) var preview = ""
    @Published private(set) var result = ""
    @Published private(set) var computerMode = ComputerMode.tasks
    @Published var options = TaskOptions()
#if FLOW_COMPUTER_PLANS
    @Published private(set) var savingAI = false
    var computerAI: ComputerAI { options.ai }
    private let keyStore: Bridge
#endif
    @Published private(set) var reviewMode: ReviewMode
    let providers: AIProviderStore
    private var providerObserver: AnyCancellable?
    @Published private var catalog: AIProviderStore.Catalog?

    // A saved chat stays with the CLI that received the first question.
    private var chatProviders = [String: String]()
    @Published private(set) var saveLocally = false
    private let speaker: AskSpeaker
    // Stop revokes this turn even if more text or its final answer arrives.
    private var streamingTurn: UUID?
    @Published private(set) var streamReplies: Bool
    private let appIsActive: @MainActor () -> Bool
    // An explicit Finish with no words leaves the mic off until the user retries.
    enum VoiceTake { case opening, followUp }
    private var retryTake: VoiceTake?
    var needsVoiceRetry: Bool { voiceChat && retryTake != nil }
    @Published private(set) var speakingID: UUID?
    @Published private(set) var paused = false
    @Published private(set) var readingLine: Int?
    private var bookmark: (id: UUID, line: Int)?
    @Published private(set) var handsFreeLab = false
    var handsFreeMicrophone: String?
    var avoidBluetooth = false
    @Published private var mic: (any ConversationInput)?
    private let makeMic: @MainActor () -> any ConversationInput
    // A separate helper keeps a speech check from replacing the CLI operation.
    private let transcription: Bridge
    @Published private(set) var handsFree = false
    @Published private var pendingSend: Task<Void, Never>?
    var autoSendPending: Bool { pendingSend != nil }
    private var updatingSpeechDraft = false
    @Published private(set) var monitoring = false
    var micStarting: Bool { mic != nil && !monitoring }
    @Published private(set) var checkingSpeech = false
    private var playbackEcho = PlaybackEcho()
    var canClarify: Bool { grilling && grillStarted && interview.edit == nil && idle }
    var grillClarifying: Bool { grilling && interview.clarifying }
    var grillPromptID: UUID? { interview.promptID }
    @Published private(set) var voiceChat = false {
        didSet { if !voiceChat { handsFree = false } }
    }
    @Published private(set) var readAnswers: Bool
    private var askVisible = true
    @Published private(set) var grillLab = false
    @Published private var interview = GrillInterview()
    private var grillDrafts = [String: (thread: String, step: GrillStep?)]()
    var grilling: Bool { grillLab && interview.active }
    var grillPrompt: GrillCard? { interview.prompt }
    var grillDecisions: [GrillDecision] { interview.decisions }
    var grillStarted: Bool { interview.started }
    var grillRevision: Int? { interview.revision }
    var grillWrapping: Bool { interview.edit == .wrap }

    private static func localThread(_ thread: String?) -> Bool { thread?.hasPrefix("local-") == true }
    func isLocalChat(_ name: String) -> Bool { Self.localThread(threads[name]) }
    var localConversation: Bool { conversation.map(isLocalChat) == true }

    private func providerID(for name: String) -> String {
        chatProviders[name] ?? (isLocalChat(name) ? "" : "codex")
    }

    func providerLabel(for name: String) -> String {
        let id = providerID(for: name)
        return catalog?.choices.first { $0.id == id }?.label ?? (id == "codex" ? "Codex" : id)
    }

    var askProvider: AIProvider? {
        if let conversation {
            return catalog?.choices.first { $0.id == providerID(for: conversation) }
        }
        return annotation != nil || pendingAnnotation != nil ? catalog?.codex : catalog?.selected
    }
    var defaultProvider: AIProvider? { catalog?.selected }
    var needsProviderSwitch: Bool { localConversation && askProvider?.id != defaultProvider?.id }
    var continuingChat: Bool { conversation != nil || askProvider?.supportsThreads == true || saveLocally }
    var canSendQuestion: Bool {
        pendingAnnotation == nil && !needsProviderSwitch && askProvider?.installed == true && askProvider?.ask == true &&
        (!grilling || (continuingChat && annotation == nil))
    }

    func setGrillLab(_ enabled: Bool) {
        guard grillLab != enabled else { return }
        if !enabled {
            if grilling { endVoiceChat() }
            resetGrillEdit()
            for (name, saved) in grillDrafts where saved.step?.action == .wrap {
                if drafts[name] == "Wrap up" { drafts[name] = nil }
            }
            grillDrafts.removeAll()
            interview.active = false
        }
        grillLab = enabled
    }

    var canEditInterview: Bool {
        grillLab && mode == .ask && idle && ready && speakingID == nil
    }

    var canToggleGrill: Bool {
        canEditInterview && interview.edit == nil &&
        (grilling || (continuingChat && canSendQuestion && annotation == nil))
    }

    func toggleGrill() {
        guard canToggleGrill else { return }
        interview.clarifying = false
        interview.active.toggle()
        error = ""
    }

    func grillChoose(_ choice: String) {
        guard canEditInterview, grilling, canSendQuestion, text.isEmpty, !grillWrapping,
              grillPrompt?.choices.contains(choice) == true else { return }
        draft = choice
    }

    func grillRevisit(_ index: Int) {
        guard grillDecisions.indices.contains(index) else { return }
        prepareGrillEdit(.revise(index))
    }

    func grillWrapUp() {
        guard turns.last?.isGrillPlan != true else { return }
        prepareGrillEdit(.wrap)
    }

    private func prepareGrillEdit(_ edit: GrillInterview.Edit) {
        guard canEditInterview, grilling, grillStarted, canSendQuestion,
              text.isEmpty, interview.edit == nil else { return }
        interview.clarifying = false
        interview.edit = edit
        draft = interview.preparedText ?? ""
    }

    func cancelGrillEdit() {
        guard canEditInterview else { return }
        resetGrillEdit()
    }

    private func resetGrillEdit() {
        guard interview.edit != nil else { return }
        let unchanged = draft == interview.preparedText
        interview.edit = nil
        if unchanged { draft = "" }
        error = ""
    }

    func setSaveLocally(_ enabled: Bool) {
        guard idle, mode == .ask, conversation == nil, askProvider?.supportsThreads == false else { return }
        if !enabled {
            endVoiceChat()
            interview.active = false
        }
        saveLocally = enabled
        error = ""
    }

    @Published private(set) var controls = [WindowControl]()
    @Published var showControls = false
    @Published var showWatches = false
    @Published var watchText = ""
    @Published private(set) var watches = [WindowWatch]()
    private var observers = [UUID: Bridge]()
    private let executable: URL?
    var flowExecutable: URL { executable ?? Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/flow") }
    @Published var showingTools = false
    @Published var showTaskHistory = false
    private let undoStack = UndoStack()
    var matchedCount: Int { watches.filter { $0.state == .matched }.count }
    @Published private(set) var task: FlowTask?
    @Published private(set) var steps = [String]()
    @Published private(set) var completed = 0
    @Published private(set) var reviewID = UUID()
    private var attempted = false
    @Published private(set) var started = Date()
    @Published private(set) var askStatus: String?
    @Published private(set) var askActivity: AskActivity?

    func elapsed(at date: Date) -> String {
        let seconds = max(0, Int(date.timeIntervalSince(started)))
        return String(format: "%02d:%02d", seconds / 60, seconds % 60)
    }

    @Published var error = "" {
        didSet { if error.isEmpty { failedQuestion = nil } }
    }
    @Published var showController = false
    @Published var showPlanner = false
    @Published var draft = "" {
        didSet {
            if oldValue != draft {
                needsTarget = false
                retryTake = nil
                if !updatingSpeechDraft {
                    if handsFree && (mic != nil || speakingID != nil) { endVoiceChat() }
                    else if !text.isEmpty { closeMic() }
                }
                if text.isEmpty && interview.clarifying { interview.clarifying = false }
            }
            if failedQuestion != nil && oldValue != draft { error = "" }
            if grillWrapping && draft != interview.preparedText { interview.edit = nil }
        }
    }
    @Published private(set) var pendingAnnotation: (image: Data, words: String)?
    @Published private var annotations = [AskDestination: Data]()

    var annotationDestination: AskDestination? { localConversation ? nil : questionDestination }

    private var questionDestination: AskDestination? {
        guard mode == .ask, ready, let workspace else { return nil }
        let thread = conversation.flatMap { threads[$0] }
        guard conversation == nil || thread != nil else { return nil }
        return AskDestination(project: workspace.identity, name: conversation, thread: thread)
    }

    var annotation: Data? { annotationDestination.flatMap { annotations[$0] } }

    func reviewAnnotation(_ image: Data, words: String) -> Bool {
        guard mode == .ask, idle, pendingAnnotation == nil, image.count <= 1_048_576,
              image.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]), words.utf8.count <= 65_536,
              NSImage(data: image) != nil else { return false }
        endVoiceChat()
        resetGrillEdit()
        interview.active = false
        pendingAnnotation = (image, words.trimmingCharacters(in: .whitespacesAndNewlines))
        return true
    }

    func attachAnnotation(to selected: AskDestination) {
        guard idle, selected == annotationDestination, annotations[selected] == nil,
              let pendingAnnotation else { return }
        annotations[selected] = pendingAnnotation.image
        if !pendingAnnotation.words.isEmpty {
            draft += (draft.isEmpty ? "" : "\n") + pendingAnnotation.words
        }
        self.pendingAnnotation = nil
    }

    func discardAnnotation() {
        guard idle else { return }
        pendingAnnotation = nil
    }

    func removeImage() {
        guard idle, let selected = annotationDestination else { return }
        annotations[selected] = nil
        if failedQuestion != nil { error = "" }
    }

    let targets: Targets
    private var threads = [String: String]()
    private var token: String?
    @Published private(set) var historyUnavailable = false
    private var titles = [String: String]()
    private var recovered = [Turn]()
    private var drafts = [String?: String]()
    private let operation: Bridge
    private let discovery: Bridge
    private let projects: Bridge
    private let controllers: Bridge
    private let defaults: UserDefaults

    init(executable: URL? = nil, defaults: UserDefaults = .standard, targets: Targets? = nil,
         speaker: AskSpeaker? = nil, makeMic: @escaping @MainActor () -> any ConversationInput = { ConversationMic() },
         appIsActive: @escaping @MainActor () -> Bool = { NSApp?.isActive == true }) {
        self.speaker = speaker ?? AskSpeaker()
        self.appIsActive = appIsActive
        self.makeMic = makeMic
        transcription = Bridge(executable: executable)
        readAnswers = defaults.bool(forKey: "ask.readAnswers")
        streamReplies = defaults.bool(forKey: "ask.streamReplies")
        self.executable = executable
        providers = executable.map { AIProviderStore(executable: $0) } ?? .shared
        self.targets = targets ?? Targets()
        self.defaults = defaults
        reviewMode = ReviewMode.load(from: defaults)
#if FLOW_COMPUTER_PLANS
        keyStore = Bridge(executable: executable)
#endif
        operation = Bridge(executable: executable)
        discovery = Bridge(executable: executable)
        projects = Bridge(executable: executable)
        controllers = Bridge(executable: executable)
#if FLOW_COMPUTER_PLANS
        options.ai = ComputerAI.load(from: defaults)
#endif
        self.speaker.onPosition = { [weak self] line, paused in
            self?.readingLine = line
            self?.paused = paused
        }
        self.speaker.onSpokenRange = { [weak self] word in
            guard let self, self.mic != nil else { return }
            self.playbackEcho.spoken(word)
        }
        providerObserver = providers.$catalog.sink { [weak self] next in
            guard let self else { return }
            if self.catalog?.selected?.id != next?.selected?.id {
                self.endVoiceChat()
                self.saveLocally = false
                if self.conversation == nil { self.interview = GrillInterview() }
            }
            if self.options.planner == .cli && self.options.cli != next?.selected {
                self.textGrant = nil
                self.options.vision = false
            }
            // An exact task submitted during initial discovery has no AI
            // destination. It cannot share and must not be interrupted by
            // the arrival of the catalog.
            if let task = self.task, task.plan != nil, !task.options.buttons,
               task.options.planner == .cli, task.options.validProvider,
               task.options.cli?.id != next?.selected?.id {
                task.stop()
            }
            self.options.cli = next?.selected
            self.catalog = next
        }
    }

    var idle: Bool {
#if FLOW_COMPUTER_PLANS
        if savingAI { return false }
#endif
        return phase == .idle
    }
    var ready: Bool {
        if mode == .ask { return workspace != nil && !loading && !historyUnavailable }
        if computerMode == .tasks && options.browser { return true }
        return controller != nil && target != nil && !connecting
    }
    var canCompose: Bool { ready || (options.usesPlan && mode == .computer && surface == .tasks) }
    var autoTargets: Bool { options.usesPlan && mode == .computer && surface == .tasks && target == nil }
    var canAllowTextPlanning: Bool {
        options.usesPlan && mode == .computer && surface == .tasks && ready &&
            options.planner != .offline && options.validProvider
    }
    var automaticTextPlanning: Bool {
        guard let grant = textGrant, canAllowTextPlanning else { return false }
        return target == grant.app && options.provider == grant.provider &&
            (options.planner != .cli || grant.cli == options.cli)
    }

    func setAutomaticTextPlanning(_ enabled: Bool) {
        guard enabled else { textGrant = nil; return }
        guard idle, canAllowTextPlanning, let target, targets.isCurrent(target) else { return }
        textGrant = TextGrant(app: target, provider: options.provider, cli: options.cli)
    }

    private func permitsTextProposal(_ request: FlowTask, inConversation: Bool = false) -> Bool {
        guard task === request, automaticTextPlanning, target == request.target,
              inConversation ? targets.foreground() == request.target : appIsActive(),
              request.options.provider == options.provider, !request.options.requestsPlannerImage,
              !request.options.applications, !request.options.allowSwitch, !request.options.browser,
              !request.options.buttons, targets.isCurrent(request.target) else { return false }
        return true
    }
    var text: String { draft.trimmingCharacters(in: .whitespacesAndNewlines) }

    func launch() {
        checkHex()
        if let path = defaults.string(forKey: "project") {
            selectProject(URL(fileURLWithPath: path))
        }
    }

    func checkHex() {
        providers.refresh()
        checking = true
        discovery.start(["op": "status"]) { [weak self] event in
            guard let self else { return }
            self.checking = false
            self.hexVersion = event.capture == true ? event.version : nil
        }
    }

    func selectProject(_ folder: URL) {
        guard idle, mode == .ask else { return }
        endVoiceChat()
        let chosen = folder.resolvingSymlinksInPath().standardizedFileURL
        loading = true
        error = ""
        projects.start(["op": "list", "repo": chosen.path, "previews": true]) { [weak self] event in
            guard let self else { return }
            self.loading = false
            guard let key = event.key, let threads = event.threads else {
                self.error = self.message(event, "Choose a folder inside a Git project.")
                return
            }
            if self.workspace?.identity != key {
                self.interview = GrillInterview()
                self.grillDrafts.removeAll()
                self.titles = [:]
                self.saveLocally = false
                self.historyUnavailable = false
                self.drafts = [:]
                self.annotations = [:]
                self.turns = []
                self.conversation = nil
                self.draft = ""
            }
            for (name, previous) in self.threads where threads[name] != previous {
                self.grillDrafts[name] = nil
                // Local revisions rotate on each reply. Keep the draft for review
                // only if both the chat and its original provider still match.
                if Self.localThread(previous), Self.localThread(threads[name]),
                   let original = self.chatProviders[name], event.summaries?[name]?.provider == original {
                    continue
                }
                self.drafts[name] = nil
                self.annotations = self.annotations.filter { $0.key.name != name }
                if self.conversation == name {
                    self.interview = GrillInterview()
                    self.historyUnavailable = false
                    self.conversation = nil
                    self.turns = []
                    self.draft = ""
                }
            }
            self.threads = threads
            self.chatProviders = event.summaries?.mapValues(\.provider) ?? [:]
            self.titles = event.summaries?.mapValues(\.title) ?? [:]
            self.workspace = Selection(url: chosen, identity: key)
            self.defaults.set(chosen.path, forKey: "project")
            self.names = threads.keys.sorted(by: >)
            if let name = self.conversation { self.openChat(name) }
        }
    }

    func openChat(_ name: String?) {
        guard idle, mode == .ask, !loading else { return }
        if let name, threads[name] == nil { return }
        endVoiceChat()
        if grillLab, !historyUnavailable, let conversation, let thread = threads[conversation] {
            grillDrafts[conversation] = (thread, interview.next)
        }
        interview = GrillInterview()
        saveLocally = false
        drafts[conversation] = draft
        conversation = name
        draft = drafts[name] ?? ""
        turns = []
        recovered = []
        error = ""
        historyUnavailable = false
        guard let name, let thread = threads[name], let workspace else { return }
        phase = .restoring
        fetchHistory(workspace, name, thread, offset: 0)
    }

    private func fetchHistory(_ workspace: Selection, _ name: String, _ thread: String, offset: Int) {
        operation.start(["op": "history", "repo": workspace.url.path, "key": workspace.identity,
                         "conversation": name, "expected": thread, "offset": offset]) { [weak self] event in
            guard let self else { return }
            guard event.event == .history, event.thread == thread, let page = event.turns,
                  !page.isEmpty, event.next == nil || event.next == offset + page.count else {
                self.historyUnavailable = true
                self.recovered = []
                self.failed(event, "Unable to verify the complete conversation. Refresh and try again.")
                return
            }
            self.recovered.append(contentsOf: page.map {
                Turn(question: $0.question, answer: $0.answer, provider: self.providerLabel(for: name), grill: $0.grill)
            })
            if let next = event.next {
                self.fetchHistory(workspace, name, thread, offset: next)
                return
            }
            self.turns = self.recovered
            var restored = GrillInterview()
            for turn in self.turns { restored.accept(turn) }
            if !self.grillLab || self.pendingAnnotation != nil || self.annotations.keys.contains(where: { $0.name == name }) {
                restored.active = false
            } else if let saved = self.grillDrafts.removeValue(forKey: name), saved.thread == thread {
                restored.restoreDraft(saved.step)
            }
            self.interview = restored
            self.recovered = []
            self.titles[name] = self.turns.first.map(Self.previewTitle)
            self.phase = .idle
        }
    }

    struct ChatDeletion: Equatable {
        let project: String
        let name: String
        let thread: String
        let label: String
        let local: Bool
    }

    // A broken Codex session can still have a valid Flow link to remove.
    func deletion(for name: String) -> ChatDeletion? {
        // A confirmation sheet must never cover an automatic mic restart.
        guard idle, !loading, mode == .ask, !(voiceChat && speakingID != nil),
              let workspace, let thread = threads[name] else { return nil }
        let title = title(name), date = chatDate(name)
        return ChatDeletion(project: workspace.identity, name: name, thread: thread,
                            label: title == date ? title : "\(title) · \(date)", local: isLocalChat(name))
    }

    func deleteChat(_ selected: ChatDeletion) {
        error = ""
        let name = selected.name
        guard let workspace, deletion(for: name) == selected else {
            error = "The conversation changed. Check the list and try again."
            return
        }
        if conversation == name { endVoiceChat() }
        loading = true
        projects.start(["op": "delete", "repo": workspace.url.path, "key": selected.project,
                        "conversation": name, "expected": selected.thread]) { [weak self] event in
            guard let self else { return }
            self.loading = false
            guard event.event == .deleted, event.thread == selected.thread else {
                self.error = self.message(event, "Couldn’t delete this chat. Refresh conversations and try again.")
                return
            }
            if self.conversation == name { self.openChat(nil) }
            self.threads[name] = nil
            self.grillDrafts[name] = nil
            self.drafts[name] = nil
            self.annotations = self.annotations.filter { $0.key.name != name }
            self.titles[name] = nil
            self.chatProviders[name] = nil
            self.names.removeAll { $0 == name }
        }
    }

    func selectMode(_ next: Mode) {
        guard idle, !loading, !connecting, mode != next else { return }
        if mode == .ask { endVoiceChat(); drafts[conversation] = draft }
        mode = next
        textGrant = nil
        options.browser = false
        draft = next == .ask ? drafts[conversation] ?? "" : ""
        error = ""
        result = ""
        resetSharing()
        if next == .computer {
            targets.refresh()
            connect()
        }
    }

    private func resetSharing() {
        watchText = ""
        options.resetPermissions()
        options.windowID = nil
        controls = []
        showControls = false
    }

    func setApproveEachAction(_ enabled: Bool) {
        let mode: ReviewMode = enabled ? .action : .plan
        guard !conversationActive, options.usesPlan, mode != reviewMode, task?.canChangeReviewMode != false else { return }
        task?.changeReviewMode(mode)
        reviewMode = mode
        mode.save(to: defaults)
    }

    func disableLocalVision() {
        options.localVision = false
        if task?.plan != nil { task?.stop() }
    }

    func stopSharing() {
        textGrant = nil
        options.vision = false
        if task?.plan != nil { task?.stop() }
    }

    func selectComputerMode(_ next: ComputerMode) {
        guard idle, !connecting, mode == .computer, computerMode != next else { return }
        textGrant = nil
        resetSharing()
        options.browser = false
        computerMode = next
        draft = ""
        result = ""
        error = ""
    }

    enum Surface: String, CaseIterable {
        case tasks = "Flow Tasks", browser = "Browser", buttons = "Buttons"
    }

    var surface: Surface { computerMode == .buttons ? .buttons : options.browser ? .browser : .tasks }

    func selectSurface(_ next: Surface) {
        guard idle, mode == .computer, !connecting, next != surface else { return }
        textGrant = nil
        selectComputerMode(next == .buttons ? .buttons : .tasks)
        options.browser = next == .browser
        resetSharing()
        error = ""
        result = ""
        draft = ""
        if next != .browser && helper == nil { connect() }
    }

    func replayTask(_ goal: String, kind: String) {
        guard mode == .computer, idle, !connecting else { return }
        selectSurface(kind == "browser" ? .browser : kind == "computer" ? .buttons : .tasks)
        resetSharing()
        if !options.usesPlan { options.planner = .offline }
        if kind == "watch" {
            watchText = goal
            showWatches = true
        } else { draft = goal }
    }

    // Open a separate inverse-action review only from the receipt still on screen.
    func reviewUndo(for completed: FlowTask) {
        guard completed === task, completed.undoableStep != nil, helper != nil, !connecting else { return }
        dismissTask()
        undoLast(redo: false)
    }

    func undoLast(redo: Bool) {
        guard mode == .computer, idle, !connecting, let helper else { return }
        error = ""
        result = ""
        task = FlowTask(goal: redo ? "Redo the last undone Mac window action" : "Undo the last reversible Mac window action",
                        target: .previous, options: TaskOptions(), targets: targets,
                        controller: helper.url, identity: helper.identity, runtime: operation,
                        stack: undoStack, redo: redo)
        phase = .task
    }

    func dismissTask() {
        guard let task, [.review, .finished, .failed].contains(task.stage) else { return }
        if task.stage != .review {
            desktopConversation?.remember(task)
            if task.redo == nil { draft = "" }
            resetSharing()
        }
        if task.options.applications {
            if task.stage == .finished {
                target = task.openedApplication.flatMap { targets.isCurrent($0) ? $0 : nil }
                targets.refresh()
            } else if !task.receipts.isEmpty || task.cleanupWarning != nil {
                target = nil
            }
        }
        task.shutdown()
        self.task = nil
        phase = .idle
    }

    func connect() {
        checkController()
    }

    // The health probe can renew the trusted helper identity, never a
    // previous instruction. The person must repeat it in the current window.
    private func checkController(session: UUID? = nil, repeatTurn: Bool = false) {
        guard idle, mode == .computer, !connecting else { return }
        error = repeatTurn ? "Checking Mac control. Wait before repeating the request." : ""
        helper = nil
        let url = Bundle.main.bundleURL.appending(path: "Contents/MacOS/flow-control")
        connecting = true
        controllers.start(["op": "controller", "controller": url.path]) { [weak self] event in
            guard let self else { return }
            self.connecting = false
            if event.event == .ready, let id = event.identity, !id.isEmpty {
                self.helper = Selection(url: url, identity: id)
            }
            // A background probe on entry must not cover the composer or
            // overwrite a newer request. Report errors on an explicit check.
            if let session, !repeatTurn || self.conversationID != session || self.task != nil { return }
            if self.helper != nil {
                if repeatTurn { self.error = "Mac control is ready. Repeat your request." }
                return
            }
            let reason = self.message(event, "Check the controller and macOS Accessibility permission.")
            self.error = session != nil && reason.contains("Accessibility")
                ? "Opening apps works without Accessibility. To control them, allow Flow Voice in System Settings → Privacy & Security → Accessibility, then check again."
                : reason
        }
    }

    func selectTarget(_ app: TargetApp) {
        guard idle, mode == .computer else { return }
        let pending = needsTarget && !text.isEmpty
        if app != target {
            textGrant = nil
            if !pending { draft = "" }
            resetSharing()
        }
        needsTarget = false
        target = app
        result = ""
        error = ""
        if pending { submit() }
    }

    func useAutomaticTarget() {
        guard idle, mode == .computer, options.usesPlan else { return }
        if surface != .tasks { selectSurface(.tasks) }
        textGrant = nil
        target = nil
        needsTarget = false
        resetSharing()
        error = ""
        result = ""
    }

    func editFailedCommand() {
        guard let task, task.stage == .failed, task.receipts.isEmpty, task.cleanupWarning == nil else { return }
        let words = task.goal
        dismissTask()
        draft = words
    }

    func suggestedApplication(for task: FlowTask) -> String? {
        guard task.options.applications, task.stage == .failed, task.receipts.isEmpty,
              task.cleanupWarning == nil, let category = task.unresolvedApplication else { return nil }
        return Targets.suggestedHandler(for: category)
    }

    func reviewSuggestedApplication(_ name: String) {
        guard let task, suggestedApplication(for: task) == name else { return }
        dismissTask()
        draft = "Open " + name
        submit()
    }

    func practice() {
        guard idle, mode == .computer else { return }
        do { selectTarget(try targets.practice()) }
        catch { self.error = "Could not open Flow Practice. Reopen the complete app bundle." }
    }

    var watchCondition: String { watchText.trimmingCharacters(in: .whitespacesAndNewlines) }
    var validCondition: Bool { (1...512).contains(watchCondition.utf8.count) }

    func startWatch() {
        guard idle, ready, mode == .computer, computerMode == .tasks, validCondition,
              let helper, let target, check(target) else { return }
        let condition = watchCondition
        let watch = WindowWatch(app: target.name + " · " + String(target.id), condition: condition)
        let bridge = Bridge(executable: executable)
        watches.insert(watch, at: 0)
        observers[watch.id] = bridge
        watchText = ""
        bridge.start(["op": "watch", "controller": helper.url.path, "identity": helper.identity,
                      "pid": target.id, "text": condition]) { [weak self] event in
            guard let self, let index = self.watches.firstIndex(where: { $0.id == watch.id }) else { return }
            switch event.event {
            case .progress: break
            case .result: self.watches[index].state = .matched
            case .cancelled: self.watches[index].state = .stopped
            case .error: self.watches[index].state = .failed
            default:
                self.stopWatch(watch.id)
                self.watches[index].status = "Unexpected response. Watch stopped."
                return
            }
            self.watches[index].status = event.text ?? ""
            if event.event.terminal { self.observers[watch.id] = nil }
        }
    }

    func stopWatch(_ id: UUID) {
        guard let index = watches.firstIndex(where: { $0.id == id }), watches[index].state == .watching else { return }
        observers.removeValue(forKey: id)?.cancel()
        watches[index].state = .stopped
        watches[index].status = "Stopped"
    }

    func removeWatch(_ id: UUID) {
        stopWatch(id)
        watches.removeAll { $0.id == id }
    }

    func clearFinishedWatches() {
        watches.removeAll { $0.state != .watching }
    }

    func listControls() {
        guard idle, ready, mode == .computer, computerMode == .tasks,
              let helper, let target, check(target) else { return }
        error = ""
        controls = []
        phase = .inspecting
        operation.start(["op": "controls", "controller": helper.url.path, "identity": helper.identity,
                         "pid": target.id]) { [weak self] event in
            guard let self else { return }
            guard event.event == .controls, let controls = event.controls, !controls.isEmpty else {
                self.failed(event, "No controls found. Check the selected window.")
                return
            }
            self.phase = .idle
            self.controls = controls
            self.showControls = true
        }
    }

    func draftControl(_ control: WindowControl) {
        guard idle, showControls, let target, check(target) else { return }
        // A control label belongs to the target, so never turn it into multiple commands.
        let delimiters = [" then ", " and click ", " and press ", "; ", "\n", "\r"]
        let name = control.name.lowercased()
        let ambiguous = options.usesPlan && (
            [",", ";", " within ", " and "].contains(where: name.contains)
                || [" twice", " times", " button", ".", "?"].contains(where: name.hasSuffix)
                || ["this", "that"].contains(name) || name.hasPrefix("the "))
        guard !control.name.isEmpty, !ambiguous, !delimiters.contains(where: name.contains) else {
            error = "This label cannot be used in a click command. Choose another control."
            showControls = false
            controls = []
            return
        }
        let instruction = options.usesPlan ? "Click " + control.name : "Click control " + control.ref + " " + control.name
        draft = text.isEmpty ? instruction : text + ", then " + instruction
        showControls = false
        controls = []
    }

    func setStreamReplies(_ enabled: Bool) {
        streamReplies = enabled
        defaults.set(enabled, forKey: "ask.streamReplies")
        if !enabled && streamingTurn != nil { endVoiceChat() }
    }

    func setReadAnswers(_ enabled: Bool) {
        readAnswers = enabled
        defaults.set(enabled, forKey: "ask.readAnswers")
        if !enabled { endVoiceChat() }
    }

    func showAsk() { askVisible = true }

    func leaveAsk() {
        askVisible = false
        endVoiceChat()
    }

    func startVoiceChat() {
        guard mode == .ask, askVisible, appIsActive(), idle, ready, canSendQuestion, continuingChat else { return }
        endVoiceChat()
        error = ""
        voiceChat = true
        if text.isEmpty { record() }
    }

    func startHandsFree() {
        guard handsFreeLab, !voiceChat, mode == .ask, askVisible, appIsActive(),
              idle, ready, canSendQuestion, continuingChat, annotation == nil else { return }
        stopPlayback()
        error = ""
        voiceChat = true
        handsFree = true
        // A typed or restored draft always needs a deliberate Send.
        if text.isEmpty { openConversationMic() }
    }

    func cancelAutoSend() {
        guard autoSendPending else { return }
        endVoiceChat()
    }

    func resignActive() {
        if mode == .computer && options.usesPlan && [.starting, .recording, .transcribing].contains(phase) {
            cancel()
            error = "Voice input stopped because Flow lost focus."
            return
        }
        // Losing focus always disarms automatic sending, even during CLI work.
        guard voiceChat, handsFree || phase != .asking || speakingID != nil else { return }
        endVoiceChat()
        error = "Voice chat stopped when Flow lost focus. Choose Voice chat → Start voice chat to continue."
    }

    func endVoiceChat() {
        bookmark = nil
        let wasActive = voiceChat
        voiceChat = false
        retryTake = nil
        stopPlayback()
        if wasActive && [.starting, .recording, .transcribing].contains(phase) { cancel() }
    }

    func setHandsFreeLab(_ enabled: Bool) {
        guard handsFreeLab != enabled else { return }
        handsFreeLab = enabled
        if !enabled && handsFree { endVoiceChat() }
    }

    func toggleClarification() {
        guard canClarify else { return }
        interview.clarifying.toggle()
    }

    func read(_ turn: Turn) {
        guard idle, mode == .ask, askVisible, turns.contains(where: { $0.id == turn.id }) else { return }
        if speakingID == turn.id { endVoiceChat(); return }
        readFrom(turn, line: 1)
    }

    private func readFrom(_ turn: Turn, line: Int, lastSentence: Bool = false) {
        guard idle, mode == .ask, askVisible, turns.contains(where: { $0.id == turn.id }) else { return }
        let follow = voiceChat && (handsFree || turns.last?.id == turn.id)
        stopPlayback()
        speak(turn, followUp: follow, from: line, lastSentence: lastSentence)
    }

    private func closeMic() {
        cancelCountdown()
        transcription.cancel()
        mic?.stop()
        mic = nil
        monitoring = false
    }

    private func stopPlayback() {
        streamingTurn = nil
        closeMic()
        // Clear the request before stopping, so an intentional stop isn't a speech failure.
        speakingID = nil
        speaker.stop()
        playbackEcho = PlaybackEcho()
    }

    func toggleReading() {
        guard idle, !autoSendPending, speakingID != nil else { return }
        if paused {
            if handsFree && mic == nil && text.isEmpty {
                openConversationMic { [weak self] in _ = self?.speaker.resume() }
            } else if speaker.resume() { mic?.limit(to: nil) }
        } else if speaker.pause() {
            // A button pause always gives the user a quiet, mic-off break.
            closeMic()
        }
    }

    func repeatSentence() {
        guard idle, !autoSendPending, speakingID != nil else { return }
        if handsFree && mic == nil && text.isEmpty {
            openConversationMic { [weak self] in _ = self?.speaker.repeatSentence() }
        } else if speaker.repeatSentence() { mic?.limit(to: nil) }
    }

    private func speak(_ turn: Turn, followUp: Bool, from line: Int = 1, lastSentence: Bool = false) {
        guard !voiceChat || appIsActive() else { resignActive(); return }
        let passages = turn.passages(grillLab: grillLab)
        guard passages.indices.contains(line - 1) else {
            endVoiceChat()
            error = "There’s no text to read aloud in this answer."
            return
        }
        // Arm the hardware before the first word so even an immediate
        // interruption reaches the same input as the rest of the answer.
        if handsFree && mic == nil && text.isEmpty {
            openConversationMic { [weak self] in
                self?.speak(turn, followUp: followUp, from: line, lastSentence: lastSentence)
            }
            return
        }
        let destination = questionDestination
        speakingID = turn.id
        let completed: (Bool) -> Void = { [weak self] finished in
            guard let self, self.speakingID == turn.id else { return }
            self.speakingID = nil
            guard finished else {
                self.endVoiceChat()
                self.error = "Couldn’t read the answer aloud. Check your Mac’s spoken content voice."
                return
            }
            guard self.voiceChat, followUp else { self.closeMic(); return }
            guard self.appIsActive() else { self.resignActive(); return }
            guard self.idle, self.askVisible, self.mode == .ask, self.text.isEmpty,
                  self.ready, self.canSendQuestion, self.questionDestination == destination,
                  self.handsFree || self.turns.last?.id == turn.id else {
                self.endVoiceChat()
                return
            }
            if let mic = self.mic {
                // Keep the same input and onset buffer across the last word.
                self.started = Date()
                self.phase = self.monitoring ? .recording : .starting
                mic.limit(to: 15)
            } else {
                self.recordReply(.followUp)
            }
        }
        if streamingTurn == turn.id {
            streamingTurn = nil
            speaker.finishSpeech(passages, id: turn.id, finished: completed)
        } else {
            speaker.speak(passages, id: turn.id, from: line, lastSentence: lastSentence, finished: completed)
        }
    }

    // Playback commands stay local in both voice modes.
    @discardableResult
    func playbackRequest(_ speech: String) -> Bool {
        guard mode == .ask, askVisible, idle, text.isEmpty,
              let turn = turns.first(where: { $0.id == speakingID }) ?? turns.last else { return false }
        switch VoiceReply.parse(speech) {
        case .draft: return false
        case .pause:
            guard speakingID != nil else { return false }
            _ = speaker.pause()
            mic?.limit(to: 15)
        case .stop: endVoiceChat()
        case .resume:
            if paused { toggleReading() }
            else if let mark = bookmark, let earlier = turns.first(where: { $0.id == mark.id }) {
                bookmark = nil
                readFrom(earlier, line: mark.line)
            } else { return false }
        case .repeatSentence:
            if speakingID != nil { repeatSentence() }
            else { readFrom(turn, line: turn.passages(grillLab: grillLab).count, lastSentence: true) }
        }
        return true
    }

    private func cancelCountdown() {
        pendingSend?.cancel()
        pendingSend = nil
    }

    private func acceptsInput(_ input: any ConversationInput, destination: AskDestination, provider: AIProvider) -> Bool {
        guard mic === input, handsFree else { return false }
        guard appIsActive(), askVisible, questionDestination == destination, askProvider == provider else {
            endVoiceChat()
            return false
        }
        return true
    }

    private func openConversationMic(beforePlayback: (() -> Void)? = nil) {
        guard handsFree, voiceChat, idle, mic == nil, text.isEmpty, askVisible, appIsActive(),
              let destination = questionDestination, let provider = askProvider else { return }
        let input = makeMic()
        mic = input
        phase = .starting
        var interrupted = false
        var overlap = [String]()
        var play = beforePlayback
        let opened = input.start(device: handsFreeMicrophone, avoidBluetooth: avoidBluetooth) { [weak self, weak input] event in
            guard let self, let input, self.acceptsInput(input, destination: destination, provider: provider) else { return }
            switch event {
            case .ready:
                self.monitoring = true
                self.phase = .idle
                if let start = play {
                    play = nil
                    start()
                } else if self.speakingID == nil {
                    self.started = Date()
                    self.phase = .recording
                    input.limit(to: 15)
                }
            case .speech:
                self.cancelCountdown()
                overlap = self.playbackEcho.takeOverlap()
                interrupted = self.speaker.pause() || interrupted
                self.started = Date()
                self.phase = .recording
            case .finished(let pcm):
                self.checkingSpeech = true
                self.phase = .transcribing
                self.transcription.start(["op": "interruption", "pcm": pcm.base64EncodedString()]) {
                    [weak self, weak input, overlap] event in
                    guard let self, let input, self.acceptsInput(input, destination: destination, provider: provider) else { return }
                    self.checkingSpeech = false
                    self.phase = .idle
                    guard event.event == .transcript, let phrase = event.text else {
                        self.endVoiceChat()
                        self.error = "Couldn’t transcribe your reply. Start voice chat to try again."
                        return
                    }
                    let pausedForSpeech = interrupted
                    // Only carry a temporary pause across overlapping noise
                    // checks. An explicit pause must stay paused.
                    interrupted = false
                    let words = VoiceReply.words(phrase)
                    if words.isEmpty || PlaybackEcho.matches(words, overlap: overlap) ||
                        (pausedForSpeech && VoiceReply.acknowledgment(words)) {
                        if pausedForSpeech {
                            if input.hasPendingSpeech { interrupted = true }
                            else { _ = self.speaker.resume() }
                        }
                    } else {
                        self.acceptSpeech(phrase)
                    }
                    self.continueListening(input)
                }
            case .quietTimeout:
                self.endVoiceChat()
            case .unavailable:
                self.micUnavailable(play)
            }
        }
        if !opened { micUnavailable(play) }
    }

    private func micUnavailable(_ play: (() -> Void)?) {
        closeMic()
        phase = .idle
        handsFree = false
        error = "Hands-free input is unavailable. Review each draft before sending."
        play?()
    }

    private func acceptSpeech(_ phrase: String) {
        let reply = phrase.trimmingCharacters(in: .whitespacesAndNewlines)
        let command = VoiceReply.parse(reply)
        if VoiceReply.words(reply) == ["cancel", "send"] || command == .stop {
            endVoiceChat()
        } else if command != .draft {
            // Never turn an orphaned playback command into a CLI request.
            if !text.isEmpty || (!playbackRequest(reply) && command == .pause) { endVoiceChat() }
        } else {
            updatingSpeechDraft = true
            draft = text.isEmpty ? reply : text + " " + reply
            updatingSpeechDraft = false
        }
    }

    private func continueListening(_ input: any ConversationInput) {
        guard mic === input, handsFree, idle else { return }
        if text.isEmpty && speakingID == nil { phase = .recording }
        // retry can synchronously report the next onset, including one heard
        // while the previous phrase was being transcribed.
        input.retry()
        if !text.isEmpty && idle && !input.hasPendingSpeech {
            scheduleSend(input)
        } else if speakingID == nil || paused { input.limit(to: 15) }
    }

    private func scheduleSend(_ input: any ConversationInput) {
        guard let expected = reviewedQuestion, expected.image == nil else { endVoiceChat(); return }
        cancelCountdown()
        input.limit(to: nil)
        pendingSend = Task { [weak self, weak input] in
            do { try await Task.sleep(for: VoiceReply.reviewDelay(expected.draft)) } catch { return }
            // An onset at the deadline needs time to confirm or fade.
            if input?.possibleSpeech == true {
                do { try await Task.sleep(for: .milliseconds(220)) } catch { return }
            }
            guard let self, let input, !Task.isCancelled, self.mic === input else { return }
            self.pendingSend = nil
            guard self.handsFree, self.handsFreeLab, self.voiceChat, self.appIsActive(), self.askVisible,
                  self.mode == .ask, self.idle, !input.possibleSpeech, self.continuingChat,
                  self.reviewedQuestion == expected else { self.endVoiceChat(); return }
            self.submit()
        }
    }

    func record() {
        guard canCompose, !voiceChat || appIsActive() else { return }
        recordReply(retryTake ?? (speakingID == nil ? .opening : .followUp))
    }

    func recordReply(_ take: VoiceTake = .opening, autoFinish: Bool = false) {
        guard idle, !autoSendPending else { return }
        // The explicit Reply button switches back to reviewed dictation.
        handsFree = false
        retryTake = nil
        error = ""
        result = ""
        if speakingID != nil {
            closeMic()
            _ = speaker.pause()
        } else { stopPlayback() }
        checkingSpeech = false
        phase = .starting
        var request: [String: Any] = ["op": "record"]
        if options.usesPlan && (mode == .computer || autoFinish) { request["autoFinish"] = true }
        if mode == .ask && voiceChat {
            request["autoFinish"] = true
            if take == .followUp { request["afterPlayback"] = true }
        }
        operation.start(request) { [weak self] event in
            guard let self else { return }
            switch event.event {
            case .recording:
                // Noise can lead to another recording in this same turn.
                if self.phase == .starting { self.started = Date() }
                self.phase = .recording
            case .transcribing:
                self.checkingSpeech = self.voiceChat && self.phase == .recording
                self.phase = .transcribing
            case .transcript:
                if let speech = event.text, !speech.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    self.phase = .idle
                    if self.mode == .computer && self.options.usesPlan {
                        self.prepareSpeech(speech)
                        return
                    }
                    if self.mode == .ask && (self.speakingID != nil || self.voiceChat) && self.playbackRequest(speech) { return }
                    self.draft = self.text.isEmpty ? speech : self.text + " " + speech
                } else if self.voiceChat, event.text != nil {
                    self.retryTake = take
                } else {
                    self.voiceChat = false
                    self.error = "No speech detected. Try recording again."
                }
                self.phase = .idle
            default:
                self.voiceChat = false
                self.failed(event, "Check your speech model in Dictation & settings.")
                self.checkHex()
            }
        }
    }

    func finish() {
        guard phase == .recording else { return }
        checkingSpeech = false
        if let mic { mic.finish(); return }
        phase = .transcribing
        operation.send(["op": "finish"])
    }

    // Only turns submitted from this explicitly opened conversation can
    // proceed without manual review of a proven routine action.
    @Published private(set) var conversationActive = false
    @Published private(set) var conversationReply: String?
    private var desktopConversation: DesktopConversation?
    var conversationID: UUID? { desktopConversation?.id }
    private var savedWorkspaceDraft: String?

    func beginComputerConversation() {
        guard options.usesPlan, mode == .computer, computerMode == .tasks, idle,
              !conversationActive, !showingTools, !showTaskHistory else { return }
        desktopConversation = DesktopConversation()
        savedWorkspaceDraft = draft
        draft = ""
        error = ""
        conversationActive = true
        if helper == nil && !options.browser && !connecting { checkController(session: conversationID) }
    }

    func endComputerConversation() {
        guard conversationActive else { return }
        task?.afterLaunch = nil
        desktopConversation?.invalidate()
        desktopConversation = nil
        conversationReply = nil
        conversationActive = false
        if let task {
            if [.failed, .finished].contains(task.stage), task.cleanupWarning == nil {
                dismissTask()
            } else {
                task.stop()
            }
        }
        needsTarget = false
        if let savedWorkspaceDraft { draft = savedWorkspaceDraft }
        savedWorkspaceDraft = nil
    }

    func interruptComputerTurn() {
        guard conversationActive else { return }
        desktopConversation?.invalidate(keepPending: true)
        conversationReply = nil
        task?.afterLaunch = nil
        if task?.stage != .question { task?.interruptConversationTurn() }
    }

    enum SessionCommand { case stop, pause, resume, cancel, confirm, reference, showAgain, summary, request }

    static func sessionCommand(_ text: String) -> SessionCommand {
        let command = text.trimmingCharacters(in: .whitespacesAndNewlines.union(.punctuationCharacters)).lowercased()
            .replacingOccurrences(of: #"^(?:(?:can|could|would)\s+you\s+)?(?:please[,\s]+)?"#,
                                  with: "", options: .regularExpression)
        switch command {
        case "stop", "stop flow", "stop listening": return .stop
        case "pause", "pause task", "pause flow", "hold on", "wait": return .pause
        case "resume", "resume task", "continue", "continue task": return .resume
        case "never mind", "nevermind", "cancel", "cancel that", "stop task": return .cancel
        case "approve", "confirm", "yes", "go ahead": return .confirm
        case "click it", "press it", "click that", "press that", "click on it", "click on that",
             "tap it", "tap that", "activate it", "activate that": return .reference
        case "point to it", "show me again", "point to it again", "show it again": return .showAgain
        case "what was done", "what did you do", "what have you done", "what did we do",
             "what have you done so far", "what did you do so far", "summarize progress": return .summary
        default: return .request
        }
    }

    func submitComputerTurn(_ words: String, speechFocus: Targets.SpeechFocus? = nil) {
        let next = words.trimmingCharacters(in: .whitespacesAndNewlines)
            .replacingOccurrences(of: #"(?i)^(?:(?:no|wait)[,.\s]+)?(?:actually|instead)[,.\s]+"#,
                                  with: "", options: .regularExpression)
        guard conversationActive, let session = desktopConversation, mode == .computer,
              computerMode == .tasks, FlowTask.accepts(next) else { return }
        let id = session.id
        error = ""
        conversationReply = nil
        task?.afterLaunch = nil
        let command = Self.sessionCommand(next)
        session.invalidate(keepPending: command == .pause || command == .resume)
        switch command {
        case .stop: endComputerConversation(); return
        case .pause:
            task?.interruptConversationTurn()
            if session.pendingGoal != nil { conversationReply = "The next step is paused. Say resume to continue." }
            return
        case .resume:
            if let launch = task, launch.options.applications, session.pendingGoal != nil {
                let stamp = Self.takeoverStamp()
                let generation = session.generation
                let expected = session.expectedApp
                if launch.stage == .finished {
                    let focus = targets.speechFocus()
                    guard case let .window(app, _) = focus, app == launch.openedApplication,
                          speechFocus == nil || speechFocus == focus else {
                        error = "Bring the opened window forward, then say resume."
                        return
                    }
                    continueInOpenedWindow(launch, expected: expected, generation: generation, stamp: stamp)
                    return
                }
                if launch.readyForCorrection {
                    launch.afterLaunch = { [weak self] job in
                        self?.continueInOpenedWindow(job, expected: expected, generation: generation, stamp: stamp)
                    }
                }
            }
            guard let task, task.readyForCorrection else {
                conversationReply = "There's no paused action ready to resume."
                return
            }
            task.respond(.resume, prompt: task.promptID)
            return
        case .cancel:
            if task?.stage == .finished { dismissTask() }
            session.forgetTarget()
            task?.stop()
            return
        case .summary:
            if let task, [.finished, .failed].contains(task.stage),
               task.cleanupWarning == nil, task.outcome != "uncertain" { dismissTask() }
            conversationReply = session.summary(including: task)
            return
        case .confirm:
            error = "Use the confirmation button for a critical action."
            return
        case .showAgain, .reference:
            // A reference can narrow the request, never authorize an action.
            // Rebind locally and compare AX identity before exposing a decision.
            let candidate = task.map { DesktopConversation.Referent($0) } ?? session.referent
            guard let reference = candidate, .now < reference.expires, !options.browser,
                  command == .showAgain || reference.element != nil else {
                error = "Name the control so I can locate it in this window."
                return
            }
            let scope = reference.focus
            guard (speechFocus ?? scope) == scope, scope == targets.speechFocus() else {
                session.forgetTarget()
                error = "The window changed. Name the control again."
                return
            }
            dismissTask()
            session.forgetTarget()
            draft = (command == .showAgain ? "Point to " : "Click ") + reference.mark.label
            submitRequest(session: id, speechFocus: scope, reference: command == .reference ? reference : nil)
            return
        case .request: break
        }
        if let current = task {
            guard current.cleanupWarning == nil, current.outcome != "uncertain" else {
                error = "Check the last action before starting another request."
                return
            }
            switch current.stage {
            case .finished, .failed:
                dismissTask()
            case .stopping, .review:
                error = "Wait for Flow to finish stopping."
                return
            case .question:
                guard let answer = DesktopConversation.choice(next, in: current.plan?.review?.choices ?? []) else {
                    conversationReply = "Which one do you mean? Say the option number or its exact name."
                    return
                }
                current.respond(.answer, text: answer, prompt: current.promptID)
                return
            case .approval, .working, .paused:
                let revision = current.plan?.revision
                interruptComputerTurn()
                let prompt = current.promptID
                let generation = session.generation
                let stamp = Self.takeoverStamp()
                session.correction = Task { [weak self, weak current] in
                    // Wait for input cleanup, bound to the interrupted revision.
                    for _ in 0..<100 {
                        guard !Task.isCancelled, let self, let current, self.task === current,
                              self.desktopConversation?.generation == generation, current.plan?.revision == revision,
                              current.promptID == prompt, current.cleanupWarning == nil else { return }
                        if current.readyForCorrection {
                            guard stamp == Self.takeoverStamp() else {
                                self.error = "You took over. The previous task is paused."
                                return
                            }
                            self.correct(current, words: next, generation: generation, speechFocus: speechFocus, stamp: stamp)
                            return
                        }
                        guard current.stage == .working || current.stage == .paused else { return }
                        do { try await Task.sleep(for: .milliseconds(10)) } catch { return }
                    }
                    self?.error = "Flow couldn't confirm a pause. Check the app before continuing."
                }
                return
            }
        }
        guard idle else { return }
        session.forgetTarget()
        switch DesktopConversation.Capability.intent(next) {
        case .explain:
            conversationReply = DesktopConversation.Capability.explanation
        case .demonstrate:
            guard !options.browser else {
                conversationReply = "I can point to a control in a visible app. Open the app on the desktop first."
                return
            }
            // Only the native resolver can attest a point-only operation.
            // Do not send a recording request to a general action planner.
            draft = "Point to a visible control"
            submitRequest(session: id, speechFocus: speechFocus, demonstration: next)
        case nil:
            draft = next
            submitRequest(session: id, speechFocus: speechFocus)
        }
    }

    private func correct(_ current: FlowTask, words: String, generation: UUID,
                         speechFocus: Targets.SpeechFocus?, stamp: [UInt32]) {
        guard let session = desktopConversation, session.generation == generation,
              current.readyForCorrection else { return }
        targets.refresh()
        // A revised request in a different app cannot borrow a controller
        // bound to the previous window. Wait for cancellation and clean
        // shutdown before starting a fresh task in this conversation.
        let sameSurface: Bool
        switch targets.addressed(words, includeWindowCommands: true) {
        case .unspecified:
            sameSurface = !Targets.requestsApplications(words) && !current.options.applications &&
                DesktopConversation.Capability.intent(words) == nil
        case .missing:
            error = "Which app did you mean? Name one open app."
            return
        case .named:
            sameSurface = false
        }
        if sameSurface {
            if !current.options.browser, !current.target.isPractice {
                let live = targets.speechFocus()
                guard case let .window(app, id) = live, app == current.target,
                      speechFocus == nil || speechFocus == live,
                      current.options.windowID == nil || current.options.windowID == id else {
                    error = "The active window changed. Name the app or bring the intended window forward."
                    return
                }
            }
            current.respond(.resume, text: words, prompt: current.promptID)
            return
        }
        current.stop()
        session.correction = Task { [weak self, weak current] in
            for _ in 0..<150 {
                guard !Task.isCancelled, let self, let current, self.task === current,
                      self.desktopConversation?.generation == generation else { return }
                if current.stage == .failed {
                    guard current.cleanupWarning == nil, current.outcome == "cancelled" else {
                        self.error = "Check the last action before starting another request."
                        return
                    }
                    guard Self.takeoverStamp() == stamp else {
                        self.error = "You took over. The next request was cancelled."
                        return
                    }
                    self.submitComputerTurn(words, speechFocus: speechFocus)
                    return
                }
                do { try await Task.sleep(for: .milliseconds(10)) } catch { return }
            }
            self?.error = "Flow couldn't confirm a stop. Check the app before continuing."
        }
    }

    func prepareSpeech(_ speech: String) {
        guard mode == .computer, options.usesPlan, idle, FlowTask.accepts(speech) else { return }
        let fresh = text.isEmpty
        draft = fresh ? speech : text + " " + speech
        // Editing an existing draft and preparing a new turn are separate.
        guard fresh, appIsActive(), !showingTools, !showTaskHistory, !showController,
              !showControls, !showWatches else { return }
        submit()
    }

    // Only the explicitly started desktop conversation may request routine execution.
    func submit() { submitRequest(session: nil) }

    static func takeoverStamp() -> [UInt32] {
        // Mirror src/takeover.rs. App activation can generate synthetic
        // motion in the combined state without physical pointer movement.
        [CGEventType.leftMouseDown, .rightMouseDown, .mouseMoved, .leftMouseDragged, .rightMouseDragged,
         .keyDown, .scrollWheel, .otherMouseDown, .otherMouseDragged].map {
            CGEventSource.counterForEventType(.hidSystemState, eventType: $0)
        }
    }

    // An application can be frontmost while its first window is still
    // being created. Hold only the unfinished clause, never repeat launch.
    private func continueInOpenedWindow(_ launch: FlowTask, expected: TargetApp?,
                                        generation: UUID, stamp: [UInt32]) {
        guard let session = desktopConversation, session.generation == generation, task === launch,
              let next = session.pendingGoal else { return }
        guard launch.receipts.count == 1, launch.outcome == "verified", launch.cleanupWarning == nil,
              let app = launch.openedApplication, expected == nil || app == expected else {
            error = "I couldn't verify the opened app. Bring its window forward and repeat the next part."
            return
        }
        session.correction = Task { [weak self, weak launch] in
            let deadline = ContinuousClock.now + .seconds(2)
            var last: Targets.SpeechFocus?
            repeat {
                guard !Task.isCancelled, let self, let launch, self.task === launch,
                      self.desktopConversation?.generation == generation else { return }
                let focus = self.targets.speechFocus()
                guard Self.takeoverStamp() == stamp else {
                    self.error = "You took over. Say resume in the opened window to continue."
                    return
                }
                guard self.targets.isCurrent(app) else { break }
                if case let .window(current, _) = focus, current == app, focus == last {
                    self.dismissTask()
                    self.submitComputerTurn(next, speechFocus: focus)
                    return
                }
                last = focus
                do { try await Task.sleep(for: .milliseconds(35)) } catch { return }
            } while .now < deadline
            self?.error = "Bring the opened window forward, then say resume."
        }
    }

    private func submitRequest(session: UUID?, speechFocus: Targets.SpeechFocus? = nil,
                               reference: DesktopConversation.Referent? = nil, demonstration: String? = nil) {
        let stamp = session == nil ? nil : Self.takeoverStamp()
        guard idle, !autoSendPending, canCompose, !text.isEmpty else { return }
        error = ""
        result = ""
        if mode == .ask { ask(); return }
        needsTarget = false
#if !FLOW_COMPUTER_PLANS
        if computerMode == .buttons { inspect(text); return }
#endif
        if computerMode == .tasks && !options.browser && ["undo last", "undo flow", "redo last", "redo flow"].contains(text.lowercased().trimmingCharacters(in: .punctuationCharacters)) {
            guard session == nil else {
                conversationReply = "I can't verify a reversal here. Use Undo or Redo in the original app."
                return
            }
            undoLast(redo: text.lowercased().hasPrefix("redo"))
        }
        else {
            var request = text
            var destination = target
            var launch = false
            var window = options.windowID
            var spokenWindow: UInt32?
            var continuation: String?
            var expectedApp: TargetApp?
            if options.usesPlan, !options.browser, computerMode == .tasks, session != nil || target == nil {
                targets.refresh()
                switch targets.addressed(request, includeWindowCommands: session != nil) {
                case .named(let app, let command):
                    destination = app
                    request = command
                    if session != nil, !app.isPractice {
                        if targets.foreground() != app {
                            guard let activation = app.activation, Self.sessionCommand(command) == .request,
                                  !Targets.requestsApplications(command) else {
                                error = "Bring the intended window forward and repeat your request."
                                return
                            }
                            launch = true
                            destination = .applications
                            request = activation
                            expectedApp = app
                            continuation = command
                        } else if case let .window(current, id) = targets.speechFocus(), current == app {
                            if case let .window(onset, prior)? = speechFocus, onset == app, prior != id {
                                error = "The active window changed. Repeat your request in the intended window."
                                return
                            }
                            spokenWindow = id
                        }
                    }
                case .missing:
                    error = "Which app did you mean? Name one open app."
                    needsTarget = true
                    return
                case .unspecified:
                    if Targets.requestsApplications(request) {
                        launch = true
                        destination = .applications
                        if session != nil, let pair = Targets.launchThenAction(request) {
                            guard Self.sessionCommand(pair.action) == .request else {
                                error = "Name the control in the app you want to open."
                                return
                            }
                            request = pair.launch
                            continuation = pair.action
                        }
                    } else if target == nil || (session != nil && target?.isPractice != true) {
                        if let speechFocus {
                            guard let (app, id) = speechFocus.confirmed(against: targets.speechFocus()) else {
                                error = "Bring the intended window forward and repeat your request."
                                return
                            }
                            destination = app
                            spokenWindow = id
                        } else {
                            destination = targets.foreground()
                        }
                    }
                }
                if session != nil, let app = destination, !launch,
                   let local = Targets.windowCommand(request, app: app.name, running: targets.apps.map(\.name)) {
                    request = local
                }
                if destination != target { window = nil }
                if let spokenWindow {
                    guard window == nil || window == spokenWindow else {
                        error = "The active window changed. Bring the selected window forward."
                        return
                    }
                    window = spokenWindow
                }
                guard destination != nil else {
                    needsTarget = true
                    error = "Bring the app forward or name it in your request."
                    return
                }
            }
            let chosen: TargetApp
            if options.browser {
                chosen = .browser
            } else if launch {
                chosen = .applications
            } else {
                guard let destination, check(destination) else { return }
                guard helper != nil else {
                    if let session, !connecting {
                        checkController(session: session, repeatTurn: true)
                    } else {
                        error = connecting ? "Flow is connecting. Try again in a moment." : "Connect the Mac controller in Computer Use."
                    }
                    return
                }
                chosen = destination
            }
            if !options.usesPlan && !options.validProvider {
                error = options.planner == .cli
                    ? "Choose an available planner or change the AI provider in General."
                    : "Enter the port and model in planner settings, for example 1234/my-model."
                return
            }
            guard FlowTask.accepts(text) else {
                error = "Use a shorter task description."
                return
            }
            var submission = options
            submission.buttons = computerMode == .buttons
            submission.applications = launch
            submission.windowID = window
            if launch || (!options.browser && target != chosen) {
                submission.resetPermissions()
            }
            submission.reviewMode = session == nil ? reviewMode : .action
            if reference != nil || (demonstration != nil && request != demonstration) { submission.planner = .offline }
            task = FlowTask(goal: request, target: chosen, options: submission, targets: targets,
                            controller: helper?.url ?? flowExecutable, identity: helper?.identity ?? "",
                            runtime: operation, stack: undoStack)
            phase = .task
            if submission.usesPlan {
                if let session {
                    task?.routineStamp = stamp
                    if let demonstration {
                        task?.demonstration = "I can point to a control without clicking it. You can ask me to use it next."
                        task?.requestedMedia = DesktopConversation.MediaRequest(demonstration)
                    }
                    task?.reference = reference
                    if let continuation, let coordinator = desktopConversation, let stamp {
                        coordinator.queue(continuation, expected: expectedApp)
                        let generation = coordinator.generation
                        task?.afterLaunch = { [weak self] launch in
                            self?.continueInOpenedWindow(launch, expected: expectedApp, generation: generation, stamp: stamp)
                        }
                    }
                    task?.permitsRoutine = { [weak self] job in
                        guard let self, self.conversationID == session, self.conversationActive,
                              self.task === job, self.mode == .computer,
                              self.computerMode == .tasks else { return false }
                        return job.options.applications || job.options.browser || self.targets.isCurrent(job.target)
                    }
                    task?.permitsTextProposal = { [weak self] job in
                        guard let self, self.conversationID == session else { return false }
                        return self.permitsTextProposal(job, inConversation: true)
                    }
                } else {
                    task?.permitsTextProposal = { [weak self] in self?.permitsTextProposal($0) == true }
                }
                options.resetPermissions()
                task?.start()
            }
        }
    }

    private var failedQuestion: ReviewedQuestion?
    private var reviewedQuestion: ReviewedQuestion? {
        guard canSendQuestion, let provider = askProvider, let destination = questionDestination,
              let project else { return nil }
        return ReviewedQuestion(draft: draft, project: project, destination: destination,
                                provider: provider, image: annotations[destination],
                                localChat: !provider.supportsThreads && continuingChat,
                                grill: grilling ? interview.next : nil)
    }

    var canRetryQuestion: Bool {
        guard idle, let failedQuestion else { return false }
        return failedQuestion == reviewedQuestion
    }

    func retryQuestion() {
        guard canRetryQuestion else { return }
        submit()
    }

    // Only known stages and cumulative counts are safe to show. Never use
    // progress text, which could contain a tool's inputs or partial output.
    private func updateAskProgress(_ event: DesktopEvent, provider: String) {
        let snapshot = event.activity?.completed
        if let snapshot, let previous = askActivity?.counts {
            guard snapshot.counts.allSatisfy({ $0.value >= previous[$0.key, default: 0] }) else { return }
        }
        switch event.stage {
        case "starting": askStatus = "Starting \(provider)…"
        case "running": askStatus = "Waiting for \(provider)…"
        case "working": askStatus = "\(provider) is thinking…"
        case "planning": askStatus = "\(provider) is planning…"
        case "reviewing":
            let subject = (snapshot ?? askActivity)?.reviewSubject ?? "results"
            askStatus = "\(provider) is reviewing \(subject)…"
        case "read": askStatus = "\(provider) is reading a file…"
        case "agent": askStatus = "\(provider) is working with an agent…"
        case "command": askStatus = "\(provider) is running a command…"
        case "search": askStatus = "\(provider) is searching…"
        case "tool": askStatus = "\(provider) is using a tool…"
        case "responding": askStatus = "\(provider) is responding…"
        case "finishing": askStatus = "Finishing \(provider)’s response…"
        default: return
        }
        if let snapshot, snapshot != askActivity { askActivity = snapshot }
    }

    private func speakPrefix(_ prefix: String, id: UUID) {
        guard !prefix.isEmpty, streamingTurn == id, askVisible, mode == .ask, phase == .asking else { return }
        guard !voiceChat || appIsActive() else {
            if speakingID != nil { resignActive() }
            return
        }
        speakingID = id
        speaker.appendSpeech(prefix, id: id) { [weak self] _ in
            // Only the verified answer can complete playback and start a follow-up.
            guard let self, self.streamingTurn == id else { return }
            self.endVoiceChat()
            self.error = "Playback stopped. You can read the completed answer aloud when it arrives."
        }
    }

    private func ask() {
        guard let reviewed = reviewedQuestion else { return }
        let question = text
        let provider = reviewed.provider
        let selected = reviewed.destination
        if let id = speakingID, let line = readingLine, paused { bookmark = (id, line) }
        stopPlayback()
        let name = provider.supportsThreads || reviewed.localChat ? (conversation ?? Self.newName()) : nil
        started = Date()
        askStatus = "Preparing question for \(provider.label)…"
        phase = .asking
        var request: [String: Any] = [
            "op": "ask", "text": question, "trust": true, "progress": true, "repo": reviewed.project.path,
            "key": selected.project, "provider": provider.id
        ]
        let turnID = UUID()
        // Hands-free arms the interruption mic before speaking. Grill cards
        // and annotated questions wait for the complete response.
        let streaming = streamReplies && (voiceChat || readAnswers) && !handsFree
            && reviewed.grill == nil && reviewed.image == nil && askVisible
        var speech = StreamingSpeechText()
        if streaming {
            request["streamSpeech"] = true
            streamingTurn = turnID
        }
        if let name { request["conversation"] = name }
        if reviewed.localChat { request["localChat"] = true }
        if let step = reviewed.grill { request["grill"] = step.request }
        if let expected = selected.thread { request["expected"] = expected }
        if let image = reviewed.image { request["annotation"] = image.base64EncodedString() }
        operation.start(request) { [weak self] event in
            guard let self else { return }
            if event.event == .speech {
                if self.streamingTurn == turnID, let delta = event.text, let prefix = speech.append(delta) {
                    self.speakPrefix(prefix, id: turnID)
                }
                return
            }
            if event.event == .progress {
                self.updateAskProgress(event, provider: provider.label)
                return
            }
            let completed = self.askActivity
            self.askStatus = nil
            self.askActivity = nil
            if event.event == .cancelled { self.cancel(); return }
            guard event.event == .answer, let answer = event.text,
                  (name != nil) == (event.thread != nil),
                  event.thread?.isEmpty != true,
                  Self.localThread(event.thread) == reviewed.localChat,
                  selected.thread == nil || (reviewed.localChat ? selected.thread != event.thread : selected.thread == event.thread) else {
                self.endVoiceChat()
                self.failedQuestion = reviewed
                if event.event == .error {
                    self.failed(event, "Check that \(provider.label) is installed and signed in.")
                    if self.error.localizedCaseInsensitiveContains("timed out") {
                        self.error += ". Your draft is still here. You can retry or narrow your question."
                    }
                } else {
                    self.failed(DesktopEvent(event: .error), "Couldn’t verify the answer from \(provider.label).")
                }
                return
            }
            self.annotations[selected] = nil
            self.drafts[self.conversation] = nil
            self.draft = ""
            let turn = Turn(question: question, answer: answer, provider: provider.label, grill: reviewed.grill,
                            elapsed: self.elapsed(at: Date()), activity: completed, id: turnID)
            self.interview.accept(turn)
            if !self.grillLab { self.interview.active = false }
            if let name, let thread = event.thread {
                // Never splice a previous one-off answer into a saved thread.
                if self.conversation == nil { self.turns = [] }
                self.conversation = name
                self.threads[name] = thread
                self.chatProviders[name] = provider.id
                self.saveLocally = false
                self.turns.append(turn)
                self.titles[name] = self.turns.first.map(Self.previewTitle)
                self.names.removeAll { $0 == name }
                self.names.insert(name, at: 0)
            } else {
                self.turns = [turn]
            }
            self.phase = .idle
            let play = self.askVisible && (self.readAnswers || self.voiceChat)
                && (!streaming || self.streamingTurn == turnID)
            if self.speakingID != turnID { self.streamingTurn = nil }
            if turn.isGrillPlan || turn.unreadableCard { self.voiceChat = false }
            if play {
                self.speak(turn, followUp: self.voiceChat)
            }
        }
    }

    private func check(_ app: TargetApp) -> Bool {
        guard targets.isCurrent(app) else {
            error = "This app has closed. Choose a running app."
            targets.refresh()
            target = nil
            resetSharing()
            return false
        }
        return true
    }

#if !FLOW_COMPUTER_PLANS
    private func inspect(_ command: String) {
        guard let helper, let target, check(target) else { return }
        steps = []
        completed = 0
        attempted = false
        phase = .inspecting
        operation.start(["op": "computer", "controller": helper.url.path, "pid": target.id,
                         "identity": helper.identity,
                         "text": command]) { [weak self] event in
            guard let self else { return }
            switch event.event {
            case .preview, .paused:
                let index = self.completed + (self.phase == .pressing ? 1 : 0)
                guard self.phase == .inspecting || self.phase == .pressing,
                      let steps = event.steps, steps.indices.contains(index), event.index == index,
                      let description = event.text,
                      let nonce = event.token, !nonce.isEmpty else {
                    self.cancel()
                    self.error = "The controller returned an invalid preview."
                    return
                }
                self.preview = description
                self.token = nonce
                self.steps = steps
                self.completed = index
                self.reviewID = UUID()
                self.phase = event.event == .paused ? .paused : .reviewing
            case .result where self.phase == .pressing:
                self.result = event.text ?? "Check the target app for the result."
                self.draft = ""
                self.phase = .idle
            default:
                self.failed(event, self.phase == .pressing
                    ? "Press unconfirmed. Check the app before retrying."
                    : "Check that the app has one visible standard window and one matching button.")
            }
        }
    }

#endif

    enum ButtonCommand: String { case approve, pause, resume, replan }

    func review(_ op: ButtonCommand, id: UUID, text: String = "") {
        guard let token, let target, id == reviewID else { return }
        var message: [String: Any] = ["op": op.rawValue, "token": token]
        switch (op, phase) {
        case (.approve, .reviewing), (.pause, .reviewing), (.resume, .paused): break
        case (.replan, .paused) where FlowTask.accepts(text): message["text"] = text
        default: return
        }
        guard targets.isCurrent(target) else {
            cancel()
            error = "The target closed. Select it again."
            return
        }
        self.token = nil
        preview = ""
        if op == .approve {
            attempted = true
            draft = ""
            phase = .pressing
        } else {
            phase = .inspecting
        }
        operation.send(message)
    }

    func cancel() {
        voiceChat = false
        stopPlayback()
        guard !idle else { return }
        if let task {
            if task.stage == .review { dismissTask(); return }
            task.stop()
            return
        }
        if phase == .restoring {
            historyUnavailable = true
            recovered = []
        }
        let previous = phase
        let dispatched = phase == .pressing
        operation.cancel()
        askStatus = nil
        askActivity = nil
        phase = .idle
        preview = ""
        token = nil
        if mode == .computer && attempted && [.reviewing, .paused, .inspecting, .pressing].contains(previous) {
            result = "Stopped. Confirmed presses so far — \(completed)."
        }
        error = dispatched ? "Press unconfirmed. Check the target before trying again." : ""
    }

    func shutdown() {
        endComputerConversation()
        pendingAnnotation = nil
        annotations.removeAll()
        undoStack.clear()
        for observer in observers.values { observer.cancel() }
        observers.removeAll()
        watches.removeAll()
        showWatches = false
        showControls = false
        task?.shutdown()
        task = nil
        cancel()
        projects.cancel()
        controllers.cancel()
        discovery.cancel()
#if FLOW_COMPUTER_PLANS
        keyStore.cancel()
#endif
        targets.stopPractice()
    }

    private func failed(_ event: DesktopEvent, _ fallback: String) {
        operation.cancel()
        error = message(event, fallback)
        if phase == .pressing && !error.lowercased().contains("unconfirmed") {
            error += " Check the target before trying again."
        }
        phase = .idle
        preview = ""
        token = nil
    }

    private func message(_ event: DesktopEvent, _ fallback: String) -> String {
        guard let reason = event.text, !reason.isEmpty else { return fallback }
        return String(reason.prefix(450))
    }

    private static func newName() -> String {
        let stamp = Int(Date().timeIntervalSince1970)
        return "voice-\(stamp)-\(UUID().uuidString.prefix(6).lowercased())"
    }

    private static func previewTitle(_ turn: Turn) -> String {
        let prefix = turn.question.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars.prefix(64)
        return String(prefix).split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    func title(_ name: String) -> String {
        titles[name] ?? chatDate(name)
    }

    func chatDate(_ name: String) -> String {
        let parts = name.split(separator: "-")
        guard parts.count == 3, parts[0] == "voice", parts[1].count == 10,
              let seconds = TimeInterval(parts[1]), seconds.isFinite else { return name }
        let date = Date(timeIntervalSince1970: seconds)
        let day = Calendar.current.isDateInToday(date) ? "Today" : date.formatted(.dateTime.month().day())
        return day + " " + date.formatted(date: .omitted, time: .shortened) + " · " + parts[2].prefix(4)
    }
}

#if FLOW_COMPUTER_PLANS
extension VoiceModel {
    func saveComputerAI(_ draft: ComputerAI, key: String = "", delete: Bool = false,
                        completion: @escaping (String?) -> Void) {
        guard idle, task == nil else { return completion("Finish the current task first.") }
        // Ignore any half-edited fields for the other destinations.
        var next = computerAI
        next.planner = draft.planner
        if draft.planner == .local {
            next.localModel = draft.localModel.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if draft.planner == .byok {
            next.apiHost = draft.apiHost.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            next.apiModel = draft.apiModel.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        guard next.valid, !delete || next.planner == .byok else {
            return completion("Check the model and connection details.")
        }
        guard next.planner == .byok else {
            return persistComputerAI(next, completion: completion)
        }
        let host = next.apiHost
        let action = delete ? "delete" : key.isEmpty ? "status" : "save"
        var request = ["op": "byok", "host": host, "model": next.apiModel, "action": action]
        if action == "save" { request["key"] = key }
        savingAI = true
        keyStore.start(request) { [weak self] event in
            guard let self, event.event.terminal else { return }
            self.savingAI = false
            guard event.event == .byok, let present = event.keyPresent else {
                return completion("Couldn’t check the API key. Check the host, model and Keychain access.")
            }
            guard present != delete else { return completion("Enter an API key for this host.") }
            if delete {
                next = self.computerAI
                if next.apiHost == host {
                    next.apiHost = ""
                    next.apiModel = ""
                    if next.planner == .byok { next.planner = .offline }
                }
            }
            self.persistComputerAI(next, completion: completion)
        }
    }

    private func persistComputerAI(_ settings: ComputerAI, completion: (String?) -> Void) {
        guard let data = try? JSONEncoder().encode(settings) else {
            return completion("Couldn’t save AI settings.")
        }
        defaults.set(data, forKey: ComputerAI.preference)
        textGrant = nil
        options.resetPermissions()
        options.ai = settings
        completion(nil)
    }
}
#endif
