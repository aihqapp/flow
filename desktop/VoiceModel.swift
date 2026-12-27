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
        case .asking: return "Reading your project…"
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
    @Published var error = ""
    @Published var showController = false
    @Published var showPlanner = false
    @Published var draft = ""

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

    init(executable: URL? = nil, defaults: UserDefaults = .standard, targets: Targets? = nil) {
        self.executable = executable
        self.targets = targets ?? Targets()
        self.defaults = defaults
        operation = Bridge(executable: executable)
        discovery = Bridge(executable: executable)
        projects = Bridge(executable: executable)
        controllers = Bridge(executable: executable)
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
        checking = true
        discovery.start(["op": "status"]) { [weak self] event in
            guard let self else { return }
            self.checking = false
            self.hexVersion = event.capture == true ? event.version : nil
        }
    }

    func selectProject(_ folder: URL) {
        guard idle, mode == .ask else { return }
        let chosen = folder.resolvingSymlinksInPath().standardizedFileURL
        loading = true
        error = ""
        projects.start(["op": "list", "repo": chosen.path]) { [weak self] event in
            guard let self else { return }
            self.loading = false
            guard let key = event.key, let threads = event.threads else {
                self.error = self.message(event, "Choose a folder inside a Git project.")
                return
            }
            if self.workspace?.identity != key {
                self.titles = [:]
                self.historyUnavailable = false
                self.drafts = [:]
                self.turns = []
                self.conversation = nil
                self.draft = ""
            }
            for (name, previous) in self.threads where threads[name] != previous {
                self.titles[name] = nil
                self.drafts[name] = nil
                if self.conversation == name {
                    self.historyUnavailable = false
                    self.conversation = nil
                    self.turns = []
                    self.draft = ""
                }
            }
            self.threads = threads
            self.workspace = Selection(url: chosen, identity: key)
            self.defaults.set(chosen.path, forKey: "project")
            self.names = threads.keys.sorted(by: >)
            if let name = self.conversation { self.openChat(name) }
        }
    }

    func openChat(_ name: String?) {
        guard idle, mode == .ask, !loading else { return }
        if let name, threads[name] == nil { return }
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
            self.recovered.append(contentsOf: page.map { Turn(question: $0.question, answer: $0.answer) })
            if let next = event.next {
                self.fetchHistory(workspace, name, thread, offset: next)
                return
            }
            self.turns = self.recovered
            self.recovered = []
            self.titles[name] = self.turns.first.map { String($0.question.prefix(64)) }
            self.phase = .idle
        }
    }

    func selectMode(_ next: Mode) {
        guard idle, !loading, !connecting, mode != next else { return }
        if mode == .ask { drafts[conversation] = draft }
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

    func record() {
        guard ready else { return }
        recordReply()
    }

    func recordReply() {
        guard idle else { return }
        error = ""
        result = ""
        phase = .starting
        operation.start(["op": "record"]) { [weak self] event in
            guard let self else { return }
            switch event.event {
            case .recording:
                self.started = Date()
                self.phase = .recording
            case .transcribing:
                self.phase = .transcribing
            case .transcript:
                if let speech = event.text, !speech.isEmpty {
                    self.draft = self.text.isEmpty ? speech : self.text + " " + speech
                } else {
                    self.error = "No speech detected. Try recording again."
                }
                self.phase = .idle
            default:
                self.failed(event, "Check your speech model in Dictation & settings.")
                self.checkHex()
            }
        }
    }

    func finish() {
        guard phase == .recording else { return }
        phase = .transcribing
        operation.send(["op": "finish"])
    }

    // Only explicit submission of a reviewed draft can send to Codex.
    func submit() {
        guard idle, ready, !text.isEmpty else { return }
        error = ""
        result = ""
        if mode == .ask { ask(text) }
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
                error = "Enter the port and model in planner settings, for example 1234/my-model."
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

    private func ask(_ question: String) {
        guard let workspace else { return }
        let name = conversation ?? Self.newName()
        phase = .asking
        var request: [String: Any] = [
            "op": "ask", "text": question, "trust": true, "repo": workspace.url.path,
            "key": workspace.identity, "conversation": name
        ]
        if let expected = threads[name] { request["expected"] = expected }
        operation.start(request) { [weak self] event in
            guard let self else { return }
            guard event.event == .answer, let answer = event.text,
                  let thread = event.thread else {
                self.failed(event, "Check that Codex is installed and signed in.")
                return
            }
            self.threads[name] = thread
            self.drafts[self.conversation] = nil
            self.draft = ""
            self.conversation = name
            self.turns.append(Turn(question: question, answer: answer))
            self.titles[name] = self.turns.first.map { String($0.question.prefix(64)) }
            self.names.removeAll { $0 == name }
            self.names.insert(name, at: 0)
            self.phase = .idle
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
        phase = .idle
        preview = ""
        token = nil
        if mode == .computer && attempted && [.reviewing, .paused, .inspecting, .pressing].contains(previous) {
            result = "Stopped. Confirmed presses so far — \(completed)."
        }
        error = dispatched ? "Press unconfirmed. Check the target before trying again." : ""
    }

    func shutdown() {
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

    func title(_ name: String) -> String {
        if let title = titles[name] { return title }
        let parts = name.split(separator: "-")
        guard parts.count == 3, parts[0] == "voice", parts[1].count == 10,
              let seconds = TimeInterval(parts[1]), seconds.isFinite else { return name }
        let date = Date(timeIntervalSince1970: seconds)
        let day = Calendar.current.isDateInToday(date) ? "Today" : date.formatted(.dateTime.month().day())
        return day + " " + date.formatted(date: .omitted, time: .shortened) + " · " + parts[2].prefix(4)
    }
}
