import Combine
import ApplicationServices
import Foundation

struct TaskOptions {
    enum Planner: String, CaseIterable, Codable {
        case offline = "Offline", cli = "Default CLI", local = "Local model"
        case byok = "API key"
    }

    // This is the destination for a proposal only when local resolution
    // fails. It confers no permission to share or execute anything.
    var ai = ComputerAI()
    var planner: Planner {
        get { ai.planner }
        set { ai.planner = newValue }
    }
    var localModel: String {
        get { ai.localModel }
        set { ai.localModel = newValue }
    }
    var cli: AIProvider?
    var vision = false
    var allowSwitch = false
    var applications = false
    var browser = false
    var buttons = false
    var localVision = false
    var reviewMode = ReviewMode.plan
    var windowID: UInt32?

    var provider: String {
        switch planner {
        case .offline: return "offline"
        case .cli: return !validProvider ? "" : cli?.id ?? ""
        case .local: return "local:" + localModel.trimmingCharacters(in: .whitespacesAndNewlines)
        case .byok: return "byok:" + ai.apiHost + "/" + ai.apiModel
        }
    }

    var validProvider: Bool {
        if planner == .cli { return cli?.installed == true && cli?.planner == true }
        return ai.valid
    }

    static func validLocalModel(_ value: String) -> Bool {
        let parts = value.trimmingCharacters(in: .whitespacesAndNewlines)
            .split(separator: "/", maxSplits: 1, omittingEmptySubsequences: false)
        guard parts.count == 2, let port = UInt16(parts[0]), port > 0 else { return false }
        return (1...256).contains(parts[1].utf8.count) && parts[1].rangeOfCharacter(from: .controlCharacters) == nil
    }

    var cliLabel: String { cli?.label ?? Planner.cli.rawValue }
    var plannerLabel: String {
        let label = planner == .cli ? cliLabel : planner.rawValue
        if planner == .offline { return "AI off" }
        return validProvider ? label + " when needed" : "Set up AI"
    }
    var reviewLabel: String {
        switch planner {
        case .local: return "Local model · " + localModel
        case .cli: return cliLabel
        case .offline: return planner.rawValue
        case .byok: return ai.apiHost + " · " + ai.apiModel
        }
    }
    var supportsImages: Bool { planner == .local || (planner == .cli && cli?.id == "codex") }
    var requestsPlannerImage: Bool { !buttons && !browser && vision && supportsImages && validProvider }

    mutating func resetPermissions() {
        localVision = false
        vision = false
        allowSwitch = false
    }

    mutating func selectWindow(_ id: UInt32?) {
        guard windowID != id else { return }
        resetPermissions()
        windowID = id
    }
}

// Keep preferences separate from task state. Neither the API key nor a
// window ID or one-task permission can enter this record.
struct ComputerAI: Codable, Equatable {
    static let preference = "computer.ai.v1"
    var planner: TaskOptions.Planner = .cli
    var localModel = ""
    var apiHost = ""
    var apiModel = ""

    var valid: Bool {
        switch planner {
        case .cli, .offline: return true
        case .local: return TaskOptions.validLocalModel(localModel)
        case .byok:
            return apiHost.utf8.count <= 253 && apiModel.utf8.count <= 256 &&
                apiHost.range(of: #"\A[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}\z"#, options: .regularExpression) != nil &&
                apiModel.range(of: #"\A[A-Za-z0-9][A-Za-z0-9._:-]*(?:/[A-Za-z0-9][A-Za-z0-9._:-]*)*\z"#, options: .regularExpression) != nil
        }
    }

    static func load(from defaults: UserDefaults) -> Self {
        guard defaults.object(forKey: preference) != nil else { return Self() }
        guard let data = defaults.data(forKey: preference),
              let settings = try? JSONDecoder().decode(Self.self, from: data),
              settings.valid else { return Self(planner: .offline) }
        return settings
    }

}

// Receipts stay in memory unless local undo storage was explicitly enabled.
// Rust always reconstructs and rechecks the exact proposed action.
@MainActor
final class UndoStack {
    private var edits = [String]()
    private var redos = [String]()
    func latest(redo: Bool) -> String? { redo ? redos.last : edits.last }
    func clear() { edits = []; redos = [] }

    func update(_ event: DesktopEvent) {
        switch event.undoChange {
        case "stored": clear()
        case "invalidate": redos = []
        case "dropUndo": _ = edits.popLast()
        case "dropRedo": _ = redos.popLast()
        case "push", "redo":
            guard let entry = event.undoEntry else { return }
            if event.undoChange == "push" { redos = [] }
            edits.append(entry)
            if edits.count > 25 { edits.removeFirst() }
        case "undo":
            if let entry = event.undoEntry { redos.append(entry) }
        default: break
        }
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

    @Published private(set) var goal: String
    let target: TargetApp
    let options: TaskOptions
    let redo: Bool?
    let browserSession: Bool
    let stack: UndoStack?
    @Published private(set) var stage = Stage.review {
        didSet { if stage != .working, liveAction != nil { liveAction = nil } }
    }
    @Published private(set) var liveAction: ReviewRow?

    // Only operation codes are suitable for a floating label. Unknown
    // operations never expose app data, typed values or planner text.
    nonisolated static func actionLabel(_ operation: String) -> String {
        switch operation {
        case "activate": return "Clicking"
        case "select", "select_tool": return "Selecting"
        case "set_state": return "Updating"
        case "set_text": return "Typing"
        case "point": return "Locating"
        case "open_app", "navigate": return "Opening"
        case "switch_app": return "Switching"
        case "maximize": return "Resizing"
        case "move_pointer": return "Moving"
        case "scroll": return "Scrolling"
        case "draw_rectangle": return "Drawing"
        case "wait_for": return "Waiting"
        case "read": return "Reading"
        default: return "Working"
        }
    }
    @Published private(set) var status = ""
    @Published private(set) var steps = [String]()
    @Published private(set) var promptID = UUID()
    @Published private(set) var sharedWithPlanner = false
    private(set) var unresolvedApplication: String?
    private(set) var openedApplication: TargetApp?
    // Called only for a fresh disclosure, never to authorize execution.
    var permitsTextProposal: ((FlowTask) -> Bool)?
    var permitsRoutine: ((FlowTask) -> Bool)?
    var routineStamp: [UInt32]?
    private(set) var verifiedSwitch: String?
    var turnStarted = ContinuousClock.now
    var continuesAfterLaunch = false
    var afterLaunch: ((FlowTask) -> Void)?
    var guidedElement: AXUIElement?
    var reference: DesktopConversation.Referent?
    var demonstration: String?
    var requestedMedia: DesktopConversation.MediaRequest?
    @Published private(set) var mediaFolder: URL?
    private(set) var exportFailed = false

    func finishDemonstration(_ message: String, folder: URL? = nil) {
        guard demonstration != nil, stage == .finished, outcome == "verified" else { return }
        exportFailed = folder == nil
        requestedMedia = nil
        demonstration = message
        mediaFolder = folder
        status = message + (folder.map { "\n" + $0.path } ?? "")
    }
    @Published private(set) var guidance: TaskGuidance?
    private(set) var guidanceExpiry: ContinuousClock.Instant?
    var recentGuidance: TaskGuidance? {
        guard stage == .finished, cleanupWarning == nil, let guidanceExpiry, .now < guidanceExpiry else { return nil }
        return guidance
    }
    @Published private(set) var actions = [ProposedAction]()
    @Published private(set) var plan: TaskPlan?
    @Published private(set) var outcome: String?
    @Published private(set) var cleanupWarning: String?
    @Published private var awaitingCleanup = false
    // An accepted execution decision can reach the helper even if its next
    // response is lost. Sharing and clarification never authorize input.
    private var executionApproved = false
    var receipts: [StepReceipt] { plan?.receipts ?? [] }
    var verifiedNumber: Int64? {
        guard stage == .finished, outcome == "verified", receipts.last?.outcome == "verified" else { return nil }
        return Self.verifiedNumber(status)
    }

    nonisolated static func verifiedNumber(_ status: String) -> Int64? {
        guard status.hasPrefix("Result is "), status.last == ".",
              let number = Int64(status.dropFirst("Result is ".count).dropLast()),
              status == "Result is \(number)." else { return nil }
        return number
    }
    var undoableStep: Int? {
        guard [.finished, .failed].contains(stage), stack != nil, cleanupWarning == nil,
              !receipts.contains(where: { $0.outcome == "uncertain" }) else { return nil }
        return plan?.undoOrdinal
    }
    var canChangeReviewMode: Bool {
        plan?.binding != nil && plan?.interruptPending == false &&
            [.working, .approval, .question, .paused].contains(stage)
    }
    private var expiry: Task<Void, Never>?

    var title: String {
        if stage == .approval, let review = plan?.review {
            switch review.kind {
            case .share: return "Share for planning"
            case .sensitive: return "Confirm sensitive action"
            case .action: return "Review action \(review.current)"
            default: return "Review plan"
            }
        }
        guard plan != nil, stage == .finished else { return stage.rawValue }
        if exportFailed || requestedMedia != nil { return "Partial demonstration" }
        if outcome == "verified", !receipts.isEmpty,
           receipts.allSatisfy({ ["verified", "satisfied"].contains($0.outcome) }) {
            return "Verified"
        }
        return outcome == "sent" ? "Sent to app" : "Check result"
    }
    private var token: String?
    private let runtime: Bridge
    let controller: URL
    private let identity: String
    private let targets: Targets

    init(goal: String, target: TargetApp, options: TaskOptions, targets: Targets,
         controller: URL, identity: String, runtime: Bridge, stack: UndoStack? = nil, redo: Bool? = nil, browserSession: Bool = false) {
        self.browserSession = browserSession
        self.stack = stack
        self.redo = redo
        self.goal = goal
        self.target = target
        self.options = options
        self.targets = targets
        self.controller = controller
        self.identity = identity
        self.runtime = runtime
        if redo == nil && !browserSession {
            plan = TaskPlan(mode: options.reviewMode, buttons: options.buttons, browser: options.browser,
                            applications: options.applications,
                            allowsSharing: !options.buttons && options.planner != .offline && options.validProvider,
                            allowsImage: options.requestsPlannerImage, allowsSwitch: options.allowSwitch)
        }
    }

    func start() {
        guard stage == .review else { return }
        guard options.browser || options.applications || redo != nil || targets.isCurrent(target), Self.accepts(goal) else {
            stage = .failed
            status = "Check the goal and choose a running app."
            return
        }
        stage = .working
        status = "Starting Flow…"
        var request: [String: Any]
        if browserSession {
            guard options.browser, redo == nil, permitsRoutine == nil else { return invalid() }
            // A separate, explicit offline session. Never retry a failed plan here.
            request = ["op": "browsersession"]
        } else if let redo {
            request = ["op": "undo", "redo": redo, "controller": controller.path, "identity": identity]
            request["entry"] = stack?.latest(redo: redo)
        } else if options.applications {
            request = ["op": PlannedTaskOp.applications.rawValue, "text": goal]
        } else if options.browser {
            request = ["op": PlannedTaskOp.browser.rawValue, "text": goal, "provider": options.provider]
        } else if options.buttons {
            request = ["op": PlannedTaskOp.computer.rawValue, "text": goal, "pid": target.id,
                       "controller": controller.path, "identity": identity]
        } else {
            request = ["op": PlannedTaskOp.start.rawValue, "text": goal, "pid": target.id,
                       "controller": controller.path, "identity": identity,
                       "provider": options.provider, "vision": options.requestsPlannerImage,
                       "allow_switch": options.allowSwitch]
        }
        if let plan {
            request["protocol"] = 2
            request["review_mode"] = plan.mode.rawValue
            if permitsRoutine != nil && plan.mode == .action { request["conversation"] = true }
            if !options.buttons && !options.applications { request["local_vision"] = options.localVision }
            if !options.browser && !options.applications { request["window_id"] = options.windowID }
        }
        runtime.start(request) { [weak self] event in
            self?.receive(event)
        }
    }

    static func accepts(_ text: String) -> Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.utf8.count <= 8192
    }

    private func receive(_ event: DesktopEvent) {
        guard stage != .failed && stage != .finished else { return }
        if plan != nil { return receivePlan(event) }
        // Standalone inverses and explicit browser sessions use step approval.
        guard redo != nil || browserSession, event.session == nil, event.revision == nil,
              event.receipts == nil, event.rows == nil, event.event != .review else { return invalid() }
        if !browserSession { stack?.update(event) }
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

    private func receivePlan(_ event: DesktopEvent) {
        if [.result, .cancelled, .error].contains(event.event) {
            expiry?.cancel()
            guard plan?.finish(event, stopped: stage == .stopping) == true else { return invalid() }
            outcome = event.outcome
            if event.event == .result, stage != .stopping, outcome == "verified",
               !options.browser, !options.applications, let hint = event.guidance,
               hint.pid == target.id, hint.window_id > 0, hint.launched > 0,
               options.windowID.map({ $0 == hint.window_id }) ?? true,
               !hint.label.isEmpty, hint.label.utf8.count <= 256,
               hint.label.rangeOfCharacter(from: .controlCharacters) == nil,
               receipts.last?.outcome == "verified", cleanupWarning == nil {
                guidanceExpiry = .now + .seconds(20)
                guidance = hint
            }
            if outcome == "uncertain" { warnAboutCleanup() }
            if event.event == .result, stage != .stopping, outcome == "verified",
               cleanupWarning == nil, receipts.last?.outcome == "verified",
               let state = event.switch_state, ["on", "off"].contains(state) {
                verifiedSwitch = state
            }
            if options.applications, stage != .stopping {
                if event.event == .result {
                    guard executionApproved, outcome == "verified", event.application_pid != nil,
                          event.application_started != nil, event.application_path != nil,
                          receipts.allSatisfy({ $0.outcome == "verified" }) else { return invalid() }
                    openedApplication = targets.openedApplication(event)
                } else if !executionApproved, receipts.isEmpty {
                    unresolvedApplication = event.unresolved_app
                }
            }
            status = event.text ?? "Flow stopped. Check the target before retrying."
            if requestedMedia != nil {
                status += "\nChecking whether the requested capture can be saved."
            }
            if stage == .stopping && event.event == .result {
                status = "An action may have finished before Stop. Check the target. " + status
            }
            stage = stage != .stopping && event.event == .result ? .finished : .failed
            steps = event.steps ?? steps
            if stage == .finished, options.applications, afterLaunch != nil {
                // Yield until this helper's terminal callback has unwound.
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    self.afterLaunch?(self)
                    self.afterLaunch = nil
                }
            }
            stack?.update(event)
            return
        }
        if stage == .stopping {
            if event.event == .progress, plan?.observe(event) == true { stack?.update(event) }
            return
        }
        let previousRevision = plan?.revision
        guard plan?.observe(event) == true else { return invalid() }
        // Keep the last action visible through the final readback. Only a
        // verified terminal event may turn its cursor into a success pulse.
        if let row = liveAction, event.event != .progress || previousRevision != plan?.revision ||
            event.paused == true || (receipts.count >= row.ordinal && row.ordinal != plan?.total) {
            liveAction = nil
        }
        stack?.update(event)
        if plan?.interruptPending == true {
            if let pause = plan?.takeConversationPause() {
                // The first event can itself be an eligible routine action.
                // Revoke this revision before publishing any decision UI.
                guard !awaitingCleanup, cleanupWarning == nil else { return shutdown() }
                interrupt()
                runtime.send(pause)
            }
            return
        }
        status = event.text ?? ""
        steps = event.steps ?? steps
        expiry?.cancel()
        if let review = plan?.review {
            if demonstration != nil && review.kind != .share && review.kind != .question {
                // A demonstration of pointing is read-only, even if a
                // changed peer proposes an input or a disclosure instead.
                shutdown()
                status = "I couldn't locate a visible example without taking an action."
                return
            }
            if let reference {
                // Interpret the pronoun locally. A different proposal, more
                // than one action or a changed object cannot inherit it.
                guard review.rows.count == 1, let row = review.rows.first,
                      review.current == 1, plan?.revision == 1 else { return lostReference() }
                Task { @MainActor [weak self] in
                    let valid = await reference.confirms(row)
                    guard let self, self.stage == .working, self.plan?.review?.id == review.id else { return }
                    guard valid, ContinuousClock.now < reference.expires,
                          self.targets.speechFocus() == reference.focus else { return self.lostReference() }
                    self.present(review)
                }
                return
            }
            present(review)
        } else {
            stage = event.paused == true ? .paused : .working
        }
    }

    private func lostReference() {
        shutdown()
        status = "The control changed. Name the control again."
    }

    private func present(_ review: TaskReview) {
        promptID = review.id
        if let stamp = routineStamp, plan?.revision == 1, receipts.isEmpty,
           stamp != VoiceModel.takeoverStamp() {
            shutdown()
            status = "You took over before the task started. No input sent."
            return
        }
        if review.kind == .action, plan?.mode == .action,
           review.rows.first?.routine_eligible == true,
           review.rows.first?.ordinal == review.current,
           review.rows.first?.classification == .routine,
           !awaitingCleanup, cleanupWarning == nil, permitsRoutine?(self) == true {
            // Rust independently validates the bound effect and the pre-prompt
            // hardware stamp. Never synthesize a human approval.
            guard var decision = plan?.consume(review.id) else { return invalid() }
            decision["op"] = "decide"
            decision["decision"] = "routine"
            executionApproved = true
            promptID = UUID()
            stage = .working
            status = "Working…"
            liveAction = review.rows.first
            runtime.send(decision)
            return
        }
        if review.kind == .action, permitsRoutine != nil {
            shutdown()
            status = "The action is no longer bound to this request. Check the window."
            return
        }
        if review.kind == .share, !review.plannerImage, !sharedWithPlanner,
           plan?.revision == 1, receipts.isEmpty, !executionApproved,
           permitsTextProposal?(self) == true {
            // Consume the exact disclosure ID once. It never authorizes actions.
            if permitsRoutine != nil {
                guard plan?.mode == .action, var decision = plan?.consume(review.id) else { return invalid() }
                decision["op"] = "decide"
                decision["decision"] = "authorized_text"
                sharedWithPlanner = true
                promptID = UUID()
                status = "Preparing the proposal…"
                runtime.send(decision)
            } else {
                stage = .approval
                respond(.approve, prompt: review.id)
            }
            return
        }
        stage = review.kind == .question ? .question : .approval
        expiry = Task { [weak self] in
            do { try await Task.sleep(until: review.expires, clock: .continuous) } catch { return }
            guard let self, self.plan?.review?.id == review.id else { return }
            self.stop()
        }
    }

    private func invalid() {
        shutdown()
        status = cleanupWarning == nil
            ? "Unexpected Flow response. Check the target before retrying."
            : "Unexpected Flow response. Action unconfirmed. Flow won’t retry."
    }

    func changeReviewMode(_ mode: ReviewMode) {
        guard canChangeReviewMode else { return }
        plan?.requestMode(mode)
        if stage != .paused { respond(.pause, prompt: promptID) }
    }

    func interruptConversationTurn() {
        liveAction = nil
        guard plan != nil, [.working, .approval, .question].contains(stage) else { return }
        if plan?.interruptPending == true {
            plan?.pauseOnNextRevision()
            return
        }
        // Startup already owns an interrupt socket, even before we have
        // a session and revision for a resumable pause.
        guard plan?.binding != nil else { return stop() }
        respond(.pause, prompt: promptID)
    }

    // Bind each manual decision to the prompt that was actually on screen.
    func respond(_ op: Command, text: String = "", prompt: UUID? = nil) {
        if plan != nil { return respondToPlan(op, text: text, prompt: prompt) }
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

    private func respondToPlan(_ op: Command, text: String, prompt: UUID?) {
        guard plan?.interruptPending == false else { return }
        var message: [String: Any]
        switch (op, stage) {
        case (.approve, .approval), (.deny, .approval), (.answer, .question):
            guard op != .answer || Self.accepts(text), let review = plan?.review,
                  let fields = plan?.consume(prompt) else { return }
            // A real, prompt-bound click or choice starts a fresh hardware
            // baseline. A silent authorization above never changes it.
            if routineStamp != nil { routineStamp = VoiceModel.takeoverStamp() }
            if op == .approve, review.kind != .share { executionApproved = true }
            if op == .approve, review.kind == .share { sharedWithPlanner = true }
            message = fields
            if op == .answer {
                message["op"] = "answer"
                message["text"] = text
            } else {
                message["op"] = "decide"
                message["decision"] = op.rawValue
            }
        case (.pause, .working), (.pause, .approval), (.pause, .question),
             (.resume, .paused), (.replan, .working), (.replan, .approval), (.replan, .question):
            guard stage == .working || stage == .paused || promptID == prompt else { return }
            if op == .resume, !readyForCorrection { return }
            let edited = op == .replan || (op == .resume && !text.isEmpty)
            guard !edited || Self.accepts(text) else { return }
            guard let fields = plan?.binding else { return stop() }
            message = fields
            message["op"] = edited ? "replan" : op.rawValue
            if stage == .paused, let mode = plan?.pendingMode {
                message["review_mode"] = mode.rawValue
            }
            if edited {
                reference = nil
                demonstration = nil
                requestedMedia = nil
                message["text"] = text
                goal = text
            }
            // A paused revision has already been revoked. A second byte
            // would invalidate the next monitor before it can start.
            if stage != .paused { interrupt() }
            plan?.interrupt(awaitingRevision: op != .pause)
        default: return
        }
        expiry?.cancel()
        promptID = UUID()
        stage = .working
        status = "Waiting for Flow…"
        runtime.send(message)
    }

    var readyForCorrection: Bool {
        stage == .paused && plan?.interruptPending == false &&
            !awaitingCleanup && cleanupWarning == nil && !receipts.contains { $0.outcome == "uncertain" }
    }

    private func warnAboutCleanup() {
        cleanupWarning = "Flow couldn’t confirm input cleanup. Check for held keys or a pressed mouse button. " +
            (executionApproved ? "An action may have partially completed. Check the target before continuing."
                               : "Check the target before continuing.")
    }

    private func interrupt() {
        liveAction = nil
        guard !awaitingCleanup, cleanupWarning == nil else { return }
        awaitingCleanup = true
        runtime.interrupt { [weak self] receipt in
            guard let self else { return }
            self.awaitingCleanup = false
            if receipt == .unconfirmed || receipt == .missing {
                self.warnAboutCleanup()
                self.stop()
            }
        }
    }

    func stop() {
        guard [.working, .approval, .question, .paused].contains(stage) else { return }
        if plan != nil {
            // A paused task already acknowledged cleanup and has no active
            // monitor until the next revision starts.
            if stage != .paused { interrupt() }
            plan?.interrupt()
            expiry?.cancel()
        }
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
        if executionApproved { warnAboutCleanup() }
        expiry?.cancel()
        plan?.interrupt()
        runtime.cancel()
        token = nil
        stage = .failed
    }
}

// A conversation outlives its short-lived helpers. The coordinator keeps
// verified effects, never transcripts, executable rows, or provider replies.
@MainActor
final class DesktopConversation {
    enum Capability {
        case explain, demonstrate
        static let explanation = "I can open apps, locate controls, read a setting, or make an edit and check the result."

        static func intent(_ command: String) -> Self? {
            let tokens = command.lowercased().split(whereSeparator: { !$0.isLetter }).map(String.init)
            guard let first = tokens.first,
                  ["what", "tell", "explain", "demonstrate", "demo", "show", "give", "describe",
                   "please", "can", "could", "would", "make", "record", "take", "create", "capture"].contains(first) else {
                return nil
            }
            let words = Set(tokens)
            let aboutFlow = !words.isDisjoint(with: ["capability", "capabilities", "abilities", "features"]) ||
                (words.contains("you") && words.contains("can") && words.contains("do") &&
                    (words.contains("what") || words.contains("things")))
            let demo = !words.isDisjoint(with: ["demonstrate", "demonstration", "demo"])
            guard aboutFlow || demo else { return nil }
            return demo || words.contains("show") || MediaRequest(command) != nil ? .demonstrate : .explain
        }
    }

    struct MediaRequest {
        let images: Int
        let movie: Bool
        init?(_ request: String) {
            // Bind each output to an explicit request. A video mentioned
            // elsewhere in the sentence must not start a recording.
            let tokens = request.lowercased().replacingOccurrences(of: #"[,.;]"#, with: " then ", options: .regularExpression)
                .split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init)
            guard Set(tokens).isDisjoint(with: ["no", "not", "don", "without", "never", "except", "existing",
                                                "avoid", "skip", "if", "whether", "couldn", "shouldn", "how", "why"]) else { return nil }
            if ["can", "could", "would"].contains(tokens.first ?? ""),
               !tokens.dropFirst().starts(with: ["you", "demonstrate"]) &&
               !tokens.dropFirst().starts(with: ["you", "show"]) { return nil }
            let words = tokens.joined(separator: " ")
                .replacingOccurrences(of: "screen shot", with: "screenshot")
            let action = #"(?:^| (?:and|then|also|please|what you can do|your capabilities) )(?:record|make|create|capture|save|take|produce) "#
            let object = #"(?:me )?(?:(?:a|an|some|one|two|three|four|[1-4]|short|quick|brief) )*"#
            let output = #"(?:screenshots?|video|movie|clip)\b"#
            func asksFor(_ kind: String) -> Bool {
                let pattern = action + object + "(?:" + output + " and " + object + ")?" + kind + #"\b"#
                return words.range(of: pattern, options: .regularExpression) != nil
            }
            if asksFor("screenshots") {
                if words.range(of: #"\b(?:three|3) screenshots\b"#, options: .regularExpression) != nil { images = 3 }
                else if words.range(of: #"\b(?:four|4) screenshots\b"#, options: .regularExpression) != nil { images = 4 }
                else { images = 2 }
            } else { images = asksFor("screenshot") ? 1 : 0 }
            movie = asksFor("(?:video|movie|clip)")
            guard images > 0 || movie else { return nil }
        }
    }

    let id = UUID()
    private(set) var generation = UUID()
    private(set) var pendingGoal: String?
    private(set) var expectedApp: TargetApp?
    private(set) var referent: Referent?
    private var history = [String]()
    // A second distinct calculation makes an unqualified reference ambiguous.
    // Only retain enough numeric evidence to tell those cases apart.
    private var results = Set<Int64>()
    var uniqueResult: Int64? { results.count == 1 ? results.first : nil }
    var correction: Task<Void, Never>?

    func invalidate(keepPending: Bool = false) {
        generation = UUID()
        if !keepPending {
            pendingGoal = nil
            expectedApp = nil
        }
        correction?.cancel()
        correction = nil
    }

    func queue(_ goal: String, expected: TargetApp? = nil) {
        pendingGoal = goal
        expectedApp = expected
    }
    func forgetTarget() { referent = nil }

    static func choice(_ answer: String, in options: [String]) -> String? {
        let word = answer.lowercased().trimmingCharacters(in: .whitespacesAndNewlines.union(.punctuationCharacters))
        guard !word.isEmpty, !options.isEmpty else { return nil }
        let exact = options.indices.filter { options[$0].lowercased() == word }
        if exact.count == 1 { return String(exact[0] + 1) }
        let ordinal = word.replacingOccurrences(of: #"^(?:the |option |number )"#,
                                                with: "", options: .regularExpression)
            .replacingOccurrences(of: #" (?:one|option)$"#, with: "", options: .regularExpression)
        let names = ["first", "second", "third", "fourth", "fifth"]
        let index = ordinal == "last" ? options.count : Int(ordinal) ?? names.firstIndex(of: ordinal).map { $0 + 1 }
        guard let index, (1...options.count).contains(index) else { return nil }
        return String(index)
    }

    func remember(_ task: FlowTask) {
        referent = Referent(task)
        if task.cleanupWarning == nil, results.count < 2, let value = task.verifiedNumber {
            results.insert(value)
        }
        history += Self.effects(task)
        if history.count > 24 { history.removeFirst(history.count - 24) }
    }

    func summary(including task: FlowTask?) -> String {
        let items = history + (task.map(Self.effects) ?? [])
        let prefix = items.count > 12 ? "Most recently, I " : "I "
        return items.isEmpty ? "I haven't verified any actions yet."
            : prefix + items.suffix(12).joined(separator: ", then ") + "."
    }

    private static func effects(_ job: FlowTask) -> [String] {
        // Only a verified receipt is evidence. Never read aloud labels,
        // arbitrary result text, drafts or planner-supplied descriptions.
        guard job.cleanupWarning == nil else { return [] }
        if job.stage == .finished, job.outcome == "verified", !job.receipts.isEmpty {
            if let number = job.verifiedNumber { return ["verified the result \(number)"] }
            if let state = job.verifiedSwitch { return ["verified the setting was \(state)"] }
            switch job.status {
            case "Value cleared.": return ["cleared the displayed value"]
            case "Window maximized.": return ["maximized the window"]
            case "An empty editor is focused.": return ["verified an empty editor was ready"]
            default: break
            }
            if job.receipts.count == 1 {
                if job.mediaFolder != nil { return ["located a control and saved guidance from the target window"] }
                switch job.guidance?.operation {
                case "point": return ["located a control"]
                case "read": return ["read a control"]
                case "wait_for": return ["checked that a control appeared"]
                default: break
                }
            }
        }
        return job.receipts.compactMap { receipt in
            if receipt.outcome == "satisfied" { return "checked that a step was already complete" }
            guard receipt.outcome == "verified" else { return nil }
            switch job.plan?.reviewed[receipt.ordinal]?.operation {
            case "open_app": return "opened an app"
            case "switch_app": return "switched apps"
            case "maximize": return "maximized the window"
            case "clear", "clear_value": return "cleared the displayed value"
            case "set_text": return "entered text"
            case "set_state": return "changed a setting"
            case "draw_rectangle": return "drew a rectangle"
            case "scroll": return "scrolled"
            case "select", "select_tool": return "selected an item"
            case "activate": return "activated a control"
            case "point": return "located a control"
            default: return "checked the result"
            }
        }
    }

    // Controller identifiers are scoped to one helper. Retain the actual
    // AX object that was independently hit-tested when drawing the arrow.
    // Never dispatch to that object, nor use the old position as an input.
    final class Referent: @unchecked Sendable {
        let app: TargetApp
        let mark: TaskGuidance
        let expires: ContinuousClock.Instant
        let element: AXUIElement?
        var focus: Targets.SpeechFocus { .window(app, mark.window_id) }

        @MainActor init?(_ job: FlowTask) {
            guard let hint = job.recentGuidance, let expires = job.guidanceExpiry,
                  let operation = hint.operation, ["point", "read", "wait_for"].contains(operation),
                  let generation = hint.generation, generation > 0, hint.identity?.isEmpty == false,
                  hint.role?.isEmpty == false, !job.options.browser else { return nil }
            mark = hint
            app = job.target
            self.expires = expires
            element = job.guidedElement
        }

        static func matches(_ row: ReviewRow, mark: TaskGuidance) -> Bool {
            (row.operation == "activate" || (row.operation == "set_state" && mark.role == "switch")) &&
                row.target == mark.label &&
                row.role == mark.role && row.identity?.isEmpty == false &&
                (row.within ?? "") == (mark.within ?? "")
        }

        func confirms(_ row: ReviewRow) async -> Bool {
            guard Self.matches(row, mark: mark), let element, let box = row.bounds,
                  box.x.isFinite, box.y.isFinite, box.width > 0, box.height > 0,
                  box.width < 100_000, box.height < 100_000, .now < expires else { return false }
            return await Task.detached(priority: .userInitiated) {
                let system = AXUIElementCreateSystemWide()
                AXUIElementSetMessagingTimeout(system, 0.1)
                var live: AXUIElement?
                guard AXUIElementCopyElementAtPosition(system, Float(box.x + box.width / 2),
                                                       Float(box.y + box.height / 2), &live) == .success,
                      let live else { return false }
                return CFEqual(live, element)
            }.value
        }
    }
}
