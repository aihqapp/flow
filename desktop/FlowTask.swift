import Combine
import Darwin
import Foundation

// A saved location is only a picker suggestion. Review each task before
// running the original checkout (including its virtual environment).
struct FlowEngine: Equatable {
    let root: URL
    private let interpreter: URL
    private let stamp: [String]

    init?(_ location: URL) {
        // URL.standardizedFileURL shortens /private/var and /private/tmp.
        // Match Python's canonical path without resolving the venv executable.
        guard let resolved = realpath(location.path, nil) else { return nil }
        defer { free(resolved) }
        let root = URL(fileURLWithPath: String(cString: resolved))
        let files = FileManager.default
        let python = root.appending(path: ".venv/bin/python")
        guard files.isExecutableFile(atPath: python.path) else { return nil }
        var stamp = [String]()
        for entry in ["", ".venv", ".venv/bin", "flow", "flow/__init__.py", "flow/profile.py",
                      "flow/noca.py", "flow/noca_direct.py", ".venv/bin/python"] {
            let url = entry.isEmpty ? root : root.appending(path: entry)
            guard let info = try? files.attributesOfItem(atPath: url.path),
                  info[.ownerAccountID] as? UInt32 == getuid(),
                  let mode = info[.posixPermissions] as? Int,
                  entry == ".venv/bin/python" || (mode & 0o022 == 0 && info[.type] as? FileAttributeType != .typeSymbolicLink),
                  let inode = info[.systemFileNumber] as? NSNumber,
                  let modified = info[.modificationDate] as? Date else { return nil }
            stamp.append("\(inode)-\(modified.timeIntervalSince1970)")
        }
        self.root = root
        interpreter = python  // Preserve the venv symlink.
        self.stamp = stamp
    }

    @MainActor func connect() -> Bridge? {
        guard FlowEngine(root) == self,
              let script = Bundle.main.url(forResource: "FlowRuntime", withExtension: "py") else { return nil }
        return Bridge(executable: interpreter, arguments: ["-I", "-B", "-u", script.path, root.path])
    }
}

@MainActor
final class FlowTask: ObservableObject {
    enum Command: String { case approve, deny, answer, pause, resume, replan }

    enum Stage: String {
        case review = "Review task", working = "Working", paused = "Paused"
        case approval = "Approval needed", question = "Flow needs your input"
        case stopping = "Stopping…", finished = "Task complete", failed = "Task stopped"
    }

    let goal: String
    let location: URL
    @Published private(set) var stage = Stage.review
    @Published private(set) var status = ""
    @Published private(set) var steps = [String]()
    @Published private(set) var promptID = UUID()
    @Published private(set) var actions = [ProposedAction]()
    private var token: String?
    private let connect: () -> Bridge?
    private var runtime: Bridge?

    init(goal: String, location: URL, connect: @escaping () -> Bridge?) {
        self.goal = goal
        self.location = location
        self.connect = connect
    }

    func start() {
        guard stage == .review else { return }
        guard let bridge = connect(), Self.accepts(goal) else {
            stage = .failed
            status = "Check the task length and reselect your original Flow folder."
            return
        }
        runtime = bridge
        stage = .working
        status = "Starting Flow…"
        bridge.start(["op": "start", "text": goal]) { [weak self] event in
            self?.receive(event)
        }
    }

    static func accepts(_ text: String) -> Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.utf8.count <= 8192
    }

    private func receive(_ event: DesktopEvent) {
        if stage == .stopping && !event.event.terminal { return }
        token = nil
        actions = event.actions ?? []
        status = event.text ?? ""
        switch event.event {
        case .progress:
            steps = event.steps ?? []
            stage = event.paused == true ? .paused : .working
        case .question, .approval:
            guard let key = event.token, !key.isEmpty, !status.isEmpty else { return invalid() }
            if event.event == .approval && actions.isEmpty { return invalid() }
            token = key
            promptID = UUID()
            stage = event.event == .question ? .question : .approval
        case .result: stage = .finished
        case .cancelled, .error: stage = .failed
        default: invalid()
        }
        if event.event.terminal { runtime = nil }
    }

    private func invalid() {
        shutdown()
        stage = .failed
        status = "Unexpected Flow response. Check the target before retrying."
    }

    // Bind each manual decision to the prompt that was actually on screen.
    func respond(_ op: Command, text: String = "", prompt: UUID? = nil) {
        guard let runtime else { return }
        var message: [String: Any] = ["op": op.rawValue]
        switch (op, stage) {
        case (.approve, .approval), (.deny, .approval), (.answer, .question):
            guard let token, prompt == promptID else { return }
            message["token"] = token
            if op == .answer {
                guard Self.accepts(text) else { return }
                message["text"] = text
            }
        case (.pause, .working): break
        case (.pause, .approval), (.pause, .question):
            guard prompt == promptID else { return }
        case (.resume, .paused):
            guard text.isEmpty || Self.accepts(text) else { return }
            message["text"] = text
        case (.replan, .working):
            guard Self.accepts(text) else { return }
            message["text"] = text
        default: return
        }
        token = nil
        stage = .working
        status = "Waiting for Flow…"
        runtime.send(message)
    }

    func stop() {
        guard let runtime, stage != .stopping else { return }
        stage = .stopping
        token = nil
        runtime.send(["op": "cancel"])
    }

    func shutdown() {
        runtime?.cancel()
        runtime = nil
    }
}
