import Combine
import Foundation

struct TaskOptions {
    enum Planner: String, CaseIterable {
        case offline = "Offline", codex = "Codex CLI", local = "Local model"
    }

    var planner = Planner.offline
    var localModel = ""
    var vision = false
    var allowSwitch = false

    var provider: String {
        switch planner {
        case .offline: return "offline"
        case .codex: return "codex"
        case .local: return "local:" + localModel.trimmingCharacters(in: .whitespacesAndNewlines)
        }
    }

    var validProvider: Bool {
        guard planner == .local else { return true }
        let parts = provider.dropFirst("local:".count).split(separator: "/", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2, let port = UInt16(parts[0]), port > 0 else { return false }
        return (1...256).contains(parts[1].utf8.count) && parts[1].rangeOfCharacter(from: .controlCharacters) == nil
    }

    var capturesWindow: Bool { planner != .offline && vision }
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
    let target: TargetApp
    let options: TaskOptions
    @Published private(set) var stage = Stage.review
    @Published private(set) var status = ""
    @Published private(set) var steps = [String]()
    @Published private(set) var promptID = UUID()
    @Published private(set) var actions = [ProposedAction]()
    private var token: String?
    private let runtime: Bridge
    private let controller: URL
    private let identity: String
    private let targets: Targets

    init(goal: String, target: TargetApp, options: TaskOptions, targets: Targets,
         controller: URL, identity: String, runtime: Bridge) {
        self.goal = goal
        self.target = target
        self.options = options
        self.targets = targets
        self.controller = controller
        self.identity = identity
        self.runtime = runtime
    }

    func start() {
        guard stage == .review else { return }
        guard targets.isCurrent(target), Self.accepts(goal) else {
            stage = .failed
            status = "Check the goal and choose a running app."
            return
        }
        stage = .working
        status = "Starting Flow…"
        runtime.start(["op": "start", "text": goal, "pid": target.id,
                       "controller": controller.path, "identity": identity,
                       "provider": options.provider, "vision": options.capturesWindow,
                       "allow_switch": options.allowSwitch]) { [weak self] event in
            self?.receive(event)
        }
    }

    static func accepts(_ text: String) -> Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.utf8.count <= 8192
    }

    private func receive(_ event: DesktopEvent) {
        guard stage != .failed && stage != .finished else { return }
        if stage == .stopping {
            guard event.event.terminal else { return }
            stage = .failed
            steps = event.steps ?? steps
            status = event.event == .cancelled ? (event.text ?? "Stopped.")
                : "Stopped. An action may already have run. Check the target before retrying."
            return
        }
        token = nil
        actions = event.actions ?? []
        status = event.text ?? ""
        switch event.event {
        case .progress:
            steps = event.steps ?? []
            stage = event.paused == true ? .paused : .working
        case .question, .approval:
            guard let key = event.token, !key.isEmpty, !status.isEmpty else { return invalid() }
            if event.event == .approval && actions.count != 1 { return invalid() }
            token = key
            promptID = UUID()
            stage = event.event == .question ? .question : .approval
        case .result:
            steps = event.steps ?? steps
            stage = .finished
        case .cancelled, .error: stage = .failed
        default: invalid()
        }
    }

    private func invalid() {
        shutdown()
        stage = .failed
        status = "Unexpected Flow response. Check the target before retrying."
    }

    // Bind each manual decision to the prompt that was actually on screen.
    func respond(_ op: Command, text: String = "", prompt: UUID? = nil) {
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
        guard [.working, .approval, .question, .paused].contains(stage) else { return }
        stage = .stopping
        token = nil
        runtime.send(["op": "cancel"])
        // A stuck peer must not leave the user trapped on the stopping screen.
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(6))
            guard let self, self.stage == .stopping else { return }
            self.shutdown()
            self.status = "Flow did not confirm cancellation. Check the target before retrying."
        }
    }

    func shutdown() {
        guard stage != .finished && stage != .failed else { return }
        runtime.cancel()
        token = nil
        stage = .failed
    }
}
