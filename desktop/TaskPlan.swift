import Foundation

// This preference is local to the Mac. A missing key uses one approval
// per plan. Malformed stored values opt into the stricter mode.
enum ReviewMode: String {
    case plan, action

    private static let key = "computer.approveEachAction"

    static func load(from defaults: UserDefaults) -> Self {
        guard let stored = defaults.object(forKey: key) else { return .plan }
        guard let number = stored as? NSNumber, CFGetTypeID(number) == CFBooleanGetTypeID() else {
            return .action
        }
        return number.boolValue ? .action : .plan
    }

    func save(to defaults: UserDefaults) { defaults.set(self == .action, forKey: Self.key) }
}

// Only identifiers and a scoped decision can be sent back to Rust.
struct TaskReview {
    private static func displayable(_ value: String) -> Bool {
        value.utf8.count <= 65_536 && value.unicodeScalars.allSatisfy {
            switch $0.value {
            case 0x00...0x08, 0x0B...0x1F, 0x7F...0x9F, 0x202A...0x202E, 0x2066...0x2069: return false
            default: return true
            }
        }
    }

    enum Kind: String {
        case share, plan, action, sensitive, question

        var button: String {
            switch self {
            case .share: return "Share for planning"
            case .plan: return "Approve plan"
            case .action: return "Approve action"
            case .sensitive: return "Confirm action"
            case .question: return "Answer"
            }
        }
    }

    let kind: Kind
    let scope, reason: String
    let plannerImage: Bool
    let rows: [ReviewRow]
    let current: Int
    let choices: [String]
    let id = UUID()
    let expires: ContinuousClock.Instant
    private let prompt, token: String

    init?(_ event: DesktopEvent, mode: ReviewMode, now: ContinuousClock.Instant = .now) {
        guard let prompt = event.prompt, (1...256).contains(prompt.utf8.count),
              let token = event.token, (1...256).contains(token.utf8.count),
              let ttl = event.expires_in_ms, (1...300_000).contains(ttl),
              let text = event.text, (1...65_536).contains(text.utf8.count),
              let scope = event.scope, (1...8192).contains(scope.utf8.count),
              [text, scope, event.reason ?? ""].allSatisfy(Self.displayable) else { return nil }
        let rows = event.rows ?? []
        let current = event.current ?? 0
        let choices = event.choices ?? []
        guard rows.count <= 32, Set(rows.map(\.ordinal)).count == rows.count,
              rows.map(\.ordinal) == rows.map(\.ordinal).sorted(),
              rows.allSatisfy({ row in
                  (1...32).contains(row.ordinal) && !row.operation.isEmpty && !row.target.isEmpty &&
                  !row.effect.isEmpty && !row.proof.isEmpty &&
                  [row.operation, row.target, row.effect, row.values, row.proof].allSatisfy(Self.displayable)
              }), choices.count <= 512, choices.allSatisfy({ (1...8192).contains($0.utf8.count) && Self.displayable($0) }) else { return nil }
        if event.event == .question {
            guard event.kind == Kind.question.rawValue, rows.isEmpty, !choices.isEmpty else { return nil }
            kind = .question
        } else {
            guard event.event == .review, choices.isEmpty,
                  let type = event.kind.flatMap(Kind.init), type != .question else { return nil }
            // One plan approval covers all remaining routine steps. Never
            // present a partial list, a gap or a row from an earlier step.
            if type != .share {
                guard let total = event.total, (1...32).contains(total), (1...total).contains(current),
                      rows.map(\.ordinal) == Array(current...total) else { return nil }
            }
            let active = rows.first { $0.ordinal == current }
            // Eligibility belongs to one already-bound action. A future row,
            // a plan, a disclosure or a sensitive step cannot inherit it.
            guard rows.allSatisfy({ row in
                row.routine_eligible != true || (type == .action && mode == .action &&
                    row.ordinal == current && row.classification == .routine)
            }) else { return nil }
            switch type {
            case .plan: guard mode == .plan, active?.classification == .routine else { return nil }
            case .action: guard mode == .action, active?.classification == .routine else { return nil }
            case .sensitive: guard active?.classification == .sensitive else { return nil }
            case .share: guard rows.isEmpty, event.reason?.isEmpty == false else { return nil }
            case .question: return nil
            }
            kind = type
        }
        self.prompt = prompt
        self.token = token
        self.scope = scope
        self.plannerImage = event.planner_image == true
        self.reason = event.reason ?? ""
        self.rows = rows
        self.current = current
        self.choices = choices
        expires = now.advanced(by: .milliseconds(ttl))
    }

    fileprivate func fields() -> [String: Any] { ["prompt": prompt, "token": token] }
}

// The executor owns authority. This state rejects mixed peers, late prompts
// and duplicate decisions even if a view still has an enabled button.
struct TaskPlan {
    private(set) var mode: ReviewMode
    private(set) var pendingMode: ReviewMode?
    private let limit: Int
    private let allowsSharing, allowsImage, allowsSwitch, native, applications: Bool
    private var requestedImage = false
    private(set) var session: String?
    private(set) var revision = 0
    private(set) var review: TaskReview?
    private var reviewedScope: String?
    private(set) var previousScope: String?
    private(set) var total = 0
    private(set) var receipts = [StepReceipt]()
    private(set) var reviewed = [Int: ReviewRow]()
    private(set) var undoOrdinal: Int?
    private var seen = Set<String>()
    private var tokens = Set<String>()
    private enum PendingInterrupt {
        case pause, revision, pauseOnRevision, pauseReady
    }
    private var pendingInterrupt: PendingInterrupt?
    var interruptPending: Bool { pendingInterrupt != nil }
    private var awaitingRevision: Bool {
        pendingInterrupt == .revision || pendingInterrupt == .pauseOnRevision
    }
    private var paused = false

    init(mode: ReviewMode, buttons: Bool = false, browser: Bool = false, applications: Bool = false,
         allowsSharing: Bool = false, allowsImage: Bool = false, allowsSwitch: Bool = false) {
        self.mode = mode
        limit = buttons ? 12 : 32
        self.applications = applications
        native = !buttons && !browser && !applications
        self.allowsSharing = !buttons && !applications && allowsSharing
        self.allowsImage = self.allowsSharing && !browser && allowsImage
        self.allowsSwitch = native && allowsSwitch
    }

    var binding: [String: Any]? {
        guard let session else { return nil }
        return ["session": session, "revision": revision]
    }

    // Keep validating the interrupted revision under the original policy
    // until Rust acknowledges a new revision after an explicit resume.
    mutating func requestMode(_ requested: ReviewMode) {
        pendingMode = requested == mode ? nil : requested
    }

    private func valid(_ prefix: [StepReceipt], total: Int, allowUncertain: Bool = false) -> Bool {
        guard (0...limit).contains(total), prefix.count <= total, prefix.starts(with: receipts) else { return false }
        return prefix.enumerated().allSatisfy { index, step in
            step.ordinal == index + 1 && (["verified", "satisfied", "sent"].contains(step.outcome) ||
                (allowUncertain && index == prefix.count - 1 && step.outcome == "uncertain"))
        }
    }

    mutating func observe(_ event: DesktopEvent) -> Bool {
        guard let id = event.session, (1...256).contains(id.utf8.count), session == nil || id == session,
              let next = event.revision, next > 0, next >= revision, event.actions == nil,
              !paused || (awaitingRevision && next > revision),
              event.event == .progress || (event.undoChange == nil && event.undoEntry == nil) else { return false }
        if next != revision {
            paused = false
            review = nil
            total = 0
            reviewed = reviewed.filter { $0.key <= receipts.count }
            if awaitingRevision {
                if let pendingMode { mode = pendingMode }
                pendingMode = nil
                // Keep the new prompt unconsumable even when it arrives
                // before the first progress event of the new revision.
                pendingInterrupt = pendingInterrupt == .pauseOnRevision ? .pauseReady : nil
            }
        }
        revision = next
        session = id
        let prefix = event.receipts ?? receipts
        // While a revision is being prepared its length can be unknown.
        // Only the already recorded prefix may accompany an unknown total.
        // A repair's disclosure comes before the replacement rows exist.
        // Its previous plan length cannot constrain the new proposal.
        let count = event.event == .review && event.kind == "share" ? 0 : event.total ?? total
        guard (total == 0 || count == total), valid(prefix, total: count == 0 ? receipts.count : count) else { return false }
        total = count
        switch event.event {
        case .progress:
            guard event.token == nil, event.prompt == nil, event.rows == nil,
                  review == nil || (event.paused == true && prefix == receipts) else { return false }
            if event.undoChange != nil || event.undoEntry != nil {
                guard native, event.paused != true, prefix.count == receipts.count + 1 else { return false }
                switch event.undoChange {
                case "invalidate": guard event.undoEntry == nil else { return false }
                case "push", "stored":
                    guard let latest = prefix.last, latest.outcome == "verified",
                          latest.ordinal > (undoOrdinal ?? 0),
                          let row = reviewed[latest.ordinal],
                          row.classification == .routine || row.classification == .sensitive else { return false }
                    if event.undoChange == "push" {
                        guard let entry = event.undoEntry, (1...65_536).contains(entry.utf8.count) else { return false }
                    } else if event.undoEntry != nil { return false }
                    undoOrdinal = latest.ordinal
                default: return false
                }
            }
            receipts = prefix
            if event.paused == true {
                paused = true
                pendingInterrupt = nil
                review = nil
            }
            return true
        case .review, .question:
            guard review == nil, prefix == receipts, seen.count < 128, let prompt = event.prompt, let token = event.token,
                  seen.insert(prompt).inserted, tokens.insert(token).inserted,
                  let nextReview = TaskReview(event, mode: mode),
                  nextReview.rows.isEmpty || nextReview.current == receipts.count + 1 else { return false }
            if nextReview.kind == .share {
                guard allowsSharing, !allowsImage || event.planner_image != nil else { return false }
            }
            if nextReview.plannerImage {
                guard nextReview.kind == .share, allowsImage, !requestedImage else { return false }
            }
            guard nextReview.rows.allSatisfy({
                ($0.operation == "open_app") == applications &&
                    ($0.operation != "switch_app" || (allowsSwitch && ($0.classification == .sensitive ||
                        (mode == .action && $0.classification == .routine))))
            }) else { return false }
            if !interruptPending {
                previousScope = reviewedScope == nextReview.scope ? nil : reviewedScope
                reviewedScope = nextReview.scope
                for row in nextReview.rows { reviewed[row.ordinal] = row }
                review = nextReview
            }
            return true
        default: return false
        }
    }

    // Results cannot introduce a new session, revision or plan length.
    // Interrupted work may add a final uncertain receipt, never a success.
    mutating func finish(_ event: DesktopEvent, stopped: Bool = false) -> Bool {
        guard [.result, .cancelled, .error].contains(event.event),
              event.undoChange == nil, event.undoEntry == nil, event.actions == nil, event.token == nil,
              event.prompt == nil, event.rows == nil else { return false }
        let success = event.event == .result
        if session == nil {
            return event.event == .error && event.session == nil && event.revision == nil &&
                (event.receipts ?? []).isEmpty
        }
        // A bound failure must report the actual receipt prefix. Reusing
        // the last progress message could conceal an interrupted gesture.
        guard event.session == session, event.revision == revision, event.text?.isEmpty == false,
              let count = event.total, total == 0 || count == total,
              let prefix = event.receipts, let outcome = event.outcome else { return false }
        if success {
            guard !paused, !interruptPending || stopped, review == nil, total > 0, prefix.count == total,
                  outcome == (prefix.contains { $0.outcome == "sent" } ? "sent" : "verified") else { return false }
        } else {
            let expected = event.event == .error ? ["blocked", "uncertain"] : ["cancelled", "denied"]
            guard expected.contains(outcome), (outcome == "uncertain") == (prefix.last?.outcome == "uncertain") else { return false }
        }
        guard valid(prefix, total: count == 0 ? receipts.count : count, allowUncertain: !success) else { return false }
        receipts = prefix
        interrupt()
        return true
    }

    mutating func consume(_ id: UUID?, now: ContinuousClock.Instant = .now) -> [String: Any]? {
        guard let current = review, id == current.id, now < current.expires, !interruptPending,
              let binding else { return nil }
        if current.plannerImage { requestedImage = true }
        review = nil
        return binding.merging(current.fields()) { first, _ in first }
    }

    mutating func interrupt(awaitingRevision: Bool = false) {
        review = nil
        pendingInterrupt = awaitingRevision ? .revision : .pause
    }

    // The previous monitor has been revoked. Wait for a validated binding
    // before signalling its replacement. A pending pause needs no extra byte.
    mutating func pauseOnNextRevision() {
        if pendingInterrupt == .revision { pendingInterrupt = .pauseOnRevision }
    }

    mutating func takeConversationPause() -> [String: Any]? {
        guard pendingInterrupt == .pauseReady, var message = binding else { return nil }
        pendingInterrupt = .pause
        message["op"] = "pause"
        return message
    }
}
