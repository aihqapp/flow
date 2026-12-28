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
    let id = UUID()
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
         elapsed: String? = nil, activity: AskActivity? = nil) {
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
    @Published private(set) var preview = ""
    @Published private(set) var result = ""
    @Published private(set) var computerMode = ComputerMode.tasks
    @Published var options = TaskOptions()
    let providers: AIProviderStore
    private var providerObserver: AnyCancellable?
    @Published private var catalog: AIProviderStore.Catalog?

    // A saved chat stays with the CLI that received the first question.
    private var chatProviders = [String: String]()
    @Published private(set) var saveLocally = false
    private let speaker: AskSpeaker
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
        self.executable = executable
        providers = executable.map { AIProviderStore(executable: $0) } ?? .shared
        self.targets = targets ?? Targets()
        self.defaults = defaults
        operation = Bridge(executable: executable)
        discovery = Bridge(executable: executable)
        projects = Bridge(executable: executable)
        controllers = Bridge(executable: executable)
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
            if self.options.planner == .cli && self.options.cli?.id != next?.selected?.id {
                self.options.vision = false
            }
            self.options.cli = next?.selected
            self.catalog = next
        }
    }

    var idle: Bool { phase == .idle }
    var ready: Bool {
        if mode == .ask { return workspace != nil && !loading && !historyUnavailable }
        if computerMode == .tasks && options.browser { return true }
        return controller != nil && target != nil && !connecting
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
        options.vision = false
        options.allowSwitch = false
        controls = []
        showControls = false
    }

    func selectComputerMode(_ next: ComputerMode) {
        guard idle, !connecting, mode == .computer, computerMode != next else { return }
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
        options.planner = .offline
        if kind == "watch" {
            watchText = goal
            showWatches = true
        } else { draft = goal }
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
            if task.redo == nil { draft = "" }
            resetSharing()
        }
        task.shutdown()
        self.task = nil
        phase = .idle
    }

    func connect() {
        guard idle, mode == .computer, !connecting else { return }
        error = ""
        helper = nil
        let url = Bundle.main.bundleURL.appending(path: "Contents/MacOS/flow-control")
        connecting = true
        controllers.start(["op": "controller", "controller": url.path]) { [weak self] event in
            guard let self else { return }
            self.connecting = false
            if event.event == .ready, let id = event.identity, !id.isEmpty {
                self.helper = Selection(url: url, identity: id)
            } else {
                self.error = self.message(event, "Check the controller and macOS Accessibility permission.")
            }
        }
    }

    func selectTarget(_ app: TargetApp) {
        guard idle, mode == .computer else { return }
        if app != target {
            draft = ""
            resetSharing()
        }
        target = app
        result = ""
        error = ""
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
        guard !control.name.isEmpty, !delimiters.contains(where: control.name.lowercased().contains) else {
            error = "This label cannot be used in a click command. Choose another control."
            showControls = false
            controls = []
            return
        }
        let instruction = "Click control " + control.ref + " " + control.name
        draft = text.isEmpty ? instruction : text + ", then " + instruction
        showControls = false
        controls = []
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
        // Losing focus always disarms automatic sending, even during CLI work.
        guard voiceChat, handsFree || phase != .asking else { return }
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
        speaker.speak(passages, id: turn.id, from: line, lastSentence: lastSentence) { [weak self] finished in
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
        guard ready, !voiceChat || appIsActive() else { return }
        recordReply(retryTake ?? (speakingID == nil ? .opening : .followUp))
    }

    func recordReply(_ take: VoiceTake = .opening) {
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

    // Typed drafts and ordinary voice chat always use explicit submission.
    func submit() {
        guard idle, !autoSendPending, ready, !text.isEmpty else { return }
        error = ""
        result = ""
        if mode == .ask { ask() }
        else if computerMode == .buttons { inspect(text) }
        else if !options.browser && ["undo last", "undo flow", "redo last", "redo flow"].contains(text.lowercased().trimmingCharacters(in: .punctuationCharacters)) {
            undoLast(redo: text.lowercased().hasPrefix("redo"))
        }
        else {
            let chosen: TargetApp
            if options.browser {
                chosen = .browser
            } else {
                guard helper != nil, let target, check(target) else { return }
                chosen = target
            }
            if !options.validProvider {
                error = options.planner == .cli
                    ? "Choose an available planner or change the AI provider in General."
                    : "Enter the port and model in planner settings, for example 1234/my-model."
                return
            }
            guard FlowTask.accepts(text) else {
                error = "Use a shorter task description."
                return
            }
            task = FlowTask(goal: text, target: chosen, options: options, targets: targets,
                            controller: helper?.url ?? flowExecutable, identity: helper?.identity ?? "",
                            runtime: operation, stack: undoStack)
            phase = .task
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
        if let name { request["conversation"] = name }
        if reviewed.localChat { request["localChat"] = true }
        if let step = reviewed.grill { request["grill"] = step.request }
        if let expected = selected.thread { request["expected"] = expected }
        if let image = reviewed.image { request["annotation"] = image.base64EncodedString() }
        operation.start(request) { [weak self] event in
            guard let self else { return }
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
                self.voiceChat = false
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
                            elapsed: self.elapsed(at: Date()), activity: completed)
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
