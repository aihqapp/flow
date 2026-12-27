import AppKit
import Combine

enum Mode: String, CaseIterable {
    case ask = "Ask", computer = "Computer Use"
    var symbol: String { self == .ask ? "bubble.left.and.text.bubble.right" : "cursorarrow.click.2" }
}

enum Phase {
    case idle, starting, recording, transcribing, asking, inspecting, reviewing, pressing
    var label: String {
        switch self {
        case .idle: return ""
        case .starting: return "Starting Hex…"
        case .recording: return "Listening"
        case .transcribing: return "Transcribing…"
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
    @Published private(set) var started = Date()
    @Published var error = ""
    @Published var choice = Targets.suggestedController
    @Published var showController = false
    @Published var draft = ""

    let targets = Targets()
    private var threads = [String: String]()
    private var token: String?
    private var history = [String: [Turn]]()
    private var drafts = [String?: String]()
    private let operation: Bridge
    private let discovery: Bridge
    private let projects: Bridge
    private let controllers: Bridge
    private let defaults: UserDefaults

    init(executable: URL? = nil, defaults: UserDefaults = .standard) {
        self.defaults = defaults
        operation = Bridge(executable: executable)
        discovery = Bridge(executable: executable)
        projects = Bridge(executable: executable)
        controllers = Bridge(executable: executable)
    }

    var idle: Bool { phase == .idle }
    var ready: Bool {
        mode == .ask ? workspace != nil && !loading : controller != nil && target != nil && !connecting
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
                self.history = [:]
                self.drafts = [:]
                self.turns = []
                self.conversation = nil
                self.draft = ""
            }
            for (name, previous) in self.threads where threads[name] != previous {
                self.history[name] = nil
                self.drafts[name] = nil
                if self.conversation == name {
                    self.conversation = nil
                    self.turns = []
                    self.draft = ""
                }
            }
            self.threads = threads
            self.workspace = Selection(url: chosen, identity: key)
            self.defaults.set(chosen.path, forKey: "project")
            self.names = threads.keys.sorted(by: >)
        }
    }

    func openChat(_ name: String?) {
        guard idle, mode == .ask, !loading else { return }
        drafts[conversation] = draft
        conversation = name
        draft = drafts[name] ?? ""
        turns = name.flatMap { history[$0] } ?? []
        error = ""
    }

    func selectMode(_ next: Mode) {
        guard idle, !loading, !connecting, mode != next else { return }
        if mode == .ask { drafts[conversation] = draft }
        mode = next
        draft = next == .ask ? drafts[conversation] ?? "" : ""
        error = ""
        result = ""
        if next == .computer { targets.refresh() }
    }

    func connect(_ url: URL) {
        guard idle, mode == .computer, !connecting else { return }
        error = ""
        helper = nil
        connecting = true
        controllers.start(["op": "controller", "controller": url.path]) { [weak self] event in
            guard let self else { return }
            self.connecting = false
            if event.event == .ready, let id = event.identity {
                self.helper = Selection(url: url, identity: id)
            } else {
                self.error = self.message(event, "Check the controller and macOS Accessibility permission.")
            }
        }
    }

    func selectTarget(_ app: TargetApp) {
        guard idle, mode == .computer else { return }
        if app != target { draft = "" }
        target = app
        result = ""
        error = ""
    }

    func practice() {
        guard idle, mode == .computer else { return }
        do { selectTarget(try targets.practice()) }
        catch { self.error = "Could not open Flow Practice. Reopen the complete app bundle." }
    }

    func record() {
        guard idle, ready else { return }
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
                self.failed(event, "Check that Hex is running and has an active speech model.")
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
        if mode == .ask { ask(text) } else { inspect(text) }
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
            self.history[name] = self.turns
            self.names.removeAll { $0 == name }
            self.names.insert(name, at: 0)
            self.phase = .idle
        }
    }

    private func inspect(_ command: String) {
        guard let helper, let target else { return }
        guard targets.isCurrent(target) else {
            error = "This app has closed. Choose a running app."
            targets.refresh()
            return
        }
        phase = .inspecting
        operation.start(["op": "computer", "controller": helper.url.path, "pid": target.id,
                         "identity": helper.identity,
                         "text": command]) { [weak self] event in
            guard let self else { return }
            switch event.event {
            case .preview:
                guard self.phase == .inspecting, let description = event.text,
                      let nonce = event.token, !nonce.isEmpty else {
                    self.cancel()
                    self.error = "The controller returned an invalid preview."
                    return
                }
                self.preview = description
                self.token = nonce
                self.phase = .reviewing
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

    func approve() {
        guard phase == .reviewing, let token, let target else { return }
        guard targets.isCurrent(target) else {
            cancel()
            error = "The target closed. Select it again."
            return
        }
        self.token = nil
        preview = ""
        phase = .pressing
        operation.send(["op": "approve", "token": token])
    }

    func cancel() {
        guard !idle else { return }
        let dispatched = phase == .pressing
        operation.cancel()
        phase = .idle
        preview = ""
        token = nil
        error = dispatched ? "Press unconfirmed. Check the target before trying again." : ""
    }

    func shutdown() {
        cancel()
        projects.cancel()
        controllers.cancel()
        discovery.cancel()
        targets.stopPractice()
    }

    private func failed(_ event: DesktopEvent, _ fallback: String) {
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
        if let first = history[name]?.first { return String(first.question.prefix(64)) }
        let parts = name.split(separator: "-")
        guard parts.count == 3, parts[0] == "voice", parts[1].count == 10,
              let seconds = TimeInterval(parts[1]), seconds.isFinite else { return name }
        let date = Date(timeIntervalSince1970: seconds)
        let day = Calendar.current.isDateInToday(date) ? "Today" : date.formatted(.dateTime.month().day())
        return day + " " + date.formatted(date: .omitted, time: .shortened) + " · " + parts[2].prefix(4)
    }
}
