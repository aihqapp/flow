import Darwin
import Foundation

// Use the same absolute search path for Ask and the setup checklist.
func desktopEnvironment() -> [String: String] {
    var environment = ProcessInfo.processInfo.environment
    let absolute = (environment["PATH"] ?? "").split(separator: ":").filter { $0.hasPrefix("/") }
    let fallback = environment["FLOW_ENGINE_DIR"] == nil
        ? ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        : ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
    environment["PATH"] = (absolute.map(String.init) + fallback).joined(separator: ":")
    return environment
}

struct WindowControl: Decodable {
    struct Bounds: Decodable {
        let x, y, width, height: Double
    }
    var bounds: Bounds? = nil
    let ref: String
    let name: String
    let role: String
}

struct ProposedAction: Decodable {
    let name: String
    let details: String
}

// Render only the operation and proof the local executor actually reviewed.
// No coordinate, serialized action or reply from an overlay is executable.
struct ReviewRow: Decodable {
    enum Classification: String, Decodable { case routine, sensitive, inspect, blocked }
    let ordinal: Int
    let operation, target, effect, values, proof: String
    let classification: Classification
    let bounds: WindowControl.Bounds?
    var routine_eligible: Bool? = nil
    var role, identity, within: String?
}

// Positions are presentation evidence only. They are never sent back as input.
struct TaskGuidance: Decodable {
    let pid: Int32
    let window_id: UInt32
    let launched: UInt64
    let bounds, window_bounds: WindowControl.Bounds
    let label: String
    var role, identity, within, operation: String?
    var generation: UInt64?
}

struct StepReceipt: Decodable, Equatable {
    let ordinal: Int
    let outcome: String
}

struct ChatSummary: Decodable {
    let title: String
    let provider: String
}

struct StoredTurn: Decodable {
    let question: String
    let answer: String
    var grill: GrillStep?
}

// The reviewed request, not the provider's answer, identifies an interview turn.
struct GrillStep: Decodable, Equatable {
    enum Action: String, Decodable { case start, reply, clarify, revise, wrap }
    let action: Action
    var question: String?
    var index: Int?

    var request: [String: Any] {
        var fields: [String: Any] = ["action": action.rawValue]
        fields["question"] = question
        fields["index"] = index
        return fields
    }
}

struct AskActivity: Decodable, Equatable {
    enum Kind: String, Decodable, CaseIterable {
        case command, read, search, agent, tool
    }

    let command, read, search, agent, tool: UInt32
    let last: Kind

    var counts: [Kind: UInt32] {
        [.command: command, .read: read, .search: search, .agent: agent, .tool: tool]
    }
    var total: Int { counts.values.reduce(0) { $0 + Int($1) } }
}

struct AIProvider: Decodable, Identifiable, Equatable {
    let id: String
    let label: String
    let installed: Bool
    let path: String?
    let ask: Bool
    let rewrite: Bool
    let planner: Bool
    let models: [String]?
    let modelLabels: [String: String]?
    let defaultModel: String?
    let defaultEffort: String?
    let efforts: [String]?
    let customModel: Bool?
    let optionsInvalid: Bool?
    let model: String?
    let effort: String?

    var supportsThreads: Bool { id == "codex" }
    var selectable: Bool { installed && (ask || rewrite || planner) }
}

struct DesktopEvent: Decodable {
    // Activity is optional. Ignore malformed counts without losing the answer.
    struct Activity: Decodable {
        let completed: AskActivity?

        init(from decoder: Decoder) {
            guard let snapshot = try? AskActivity(from: decoder), snapshot.counts[snapshot.last] != 0 else {
                completed = nil
                return
            }
            completed = snapshot
        }
    }

    enum Kind: String, Decodable {
        case recording, transcribing, preview, paused, progress, speech, question, approval, review
        case controls, status, list, history, deleted, answer, transcript, ready, result, cancelled, error, providers, byok

        var terminal: Bool {
            switch self {
            case .recording, .transcribing, .preview, .paused, .progress, .speech, .question, .approval, .review: return false
            case .controls, .status, .list, .history, .deleted, .answer, .transcript, .ready, .result, .cancelled, .error, .providers, .byok: return true
            }
        }
    }

    let event: Kind
    var stage: String?
    var activity: Activity?
    var selected: String?
    var providers: [AIProvider]?
    var keyPresent: Bool?
    var application_pid: Int32?
    var application_path: String?
    var application_started: UInt64?
    var unresolved_app: String?
    var effortReset: Bool?
    var text: String?
    var capture: Bool?
    var version: String?
    var key: String?
    var summaries: [String: ChatSummary]?
    var threads: [String: String]?
    var thread: String?
    var identity: String?
    var token: String?
    var turns: [StoredTurn]?
    var next: Int?
    var steps: [String]?
    var index: Int?
    var paused: Bool?
    var controls: [WindowControl]?
    var actions: [ProposedAction]?
    var undoEntry: String?
    var undoChange: String?
    var session: String?
    var revision: Int?
    var prompt: String?
    var kind: String?
    var expires_in_ms: Int?
    var scope: String?
    var planner_image: Bool?
    var rows: [ReviewRow]?
    var guidance: TaskGuidance?
    var switch_state: String?
    var current: Int?
    var reason: String?
    var choices: [String]?
    var outcome: String?
    var total: Int?
    var receipts: [StepReceipt]?
}

// Only the private socket can acknowledge input cleanup. A release says
// nothing about whether the application actually performed an action.
enum InputCleanup: UInt8 {
    case neverStarted = 78, released = 82, unconfirmed = 85, missing = 0
}

// These requests always use the plan decoder in the matched app.
// Standalone Undo and Redo have their own inverse-action review.
enum PlannedTaskOp: String { case start, computer, browser, applications }

@MainActor
final class Bridge {
    private let executable: URL
    private var active: DesktopCall?

    init(executable: URL? = nil) {
        self.executable = executable ?? Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/flow")
    }

    func start(_ request: [String: Any], receive: @escaping @MainActor (DesktopEvent) -> Void) {
        cancel()
        let interrupt: TaskInterrupt?
        if request["protocol"] as? Int == 2 {
            guard let channel = TaskInterrupt() else {
                return receive(DesktopEvent(event: .error, text: "Could not prepare the task interruption channel."))
            }
            interrupt = channel
        } else { interrupt = nil }
        let call = DesktopCall(interrupt: interrupt) { [weak self] source, message in
            guard let self, active === source else { return }
            if message.event.terminal { active = nil }
            receive(message)
        }
        active = call
        call.start(executable, request)
    }

    func send(_ message: [String: Any]) {
        active?.send(message)
    }

    func interrupt(_ receive: @escaping @MainActor (InputCleanup) -> Void = { _ in }) {
        guard let channel = active?.interrupt else {
            DispatchQueue.main.async { receive(.missing) }
            return
        }
        channel.revoke(receive)
    }

    func cancel() {
        active?.cancel()
        active = nil
    }

    deinit { active?.cancel() }
}

// The private socket is separate from the possibly busy JSONL writer. Only
// v2 operations inherit its peer, as fd 2, instead of a diagnostic sink.
private final class TaskInterrupt {
    let peer: FileHandle
    private let lock = NSLock()
    // Gate delivery of later JSONL messages on the cleanup receipt. The
    // ordinary reader, keyboard and the command writer must all stay live.
    private let delivery = DispatchQueue(label: "flow.desktop.cleanup", qos: .userInitiated)
    private var socket: Int32

    init?() {
        var pair = [Int32](repeating: -1, count: 2)
        guard socketpair(AF_UNIX, SOCK_STREAM, 0, &pair) == 0 else { return nil }
        guard fcntl(pair[0], F_SETFD, FD_CLOEXEC) == 0,
              fcntl(pair[1], F_SETFD, FD_CLOEXEC) == 0,
              fcntl(pair[0], F_SETNOSIGPIPE, 1) == 0,
              fcntl(pair[0], F_SETFL, O_NONBLOCK) == 0 else {
            Darwin.close(pair[0])
            Darwin.close(pair[1])
            return nil
        }
        socket = pair[0]
        peer = FileHandle(fileDescriptor: pair[1], closeOnDealloc: true)
    }

    func revoke(_ receive: @escaping @MainActor (InputCleanup) -> Void) {
        lock.lock()
        defer { lock.unlock() }
        // Cleanup is valid only in reply to this interruption. Unexpected
        // data (including stale acknowledgements) closes the channel.
        var signal: UInt8 = 33 // !
        if socket >= 0 {
            let waiting = Darwin.recv(socket, &signal, 1, MSG_PEEK | MSG_DONTWAIT)
            if waiting >= 0 || errno != EAGAIN { disconnect() }
        }
        let reader = socket < 0 ? -1 : fcntl(socket, F_DUPFD_CLOEXEC, 3)
        let deadline = ContinuousClock.now.advanced(by: .milliseconds(250))
        delivery.async {
            let cleanup = Self.readReceipt(reader, until: deadline)
            DispatchQueue.main.async { receive(cleanup) }
        }
        guard socket >= 0 else { return }
        if Darwin.write(socket, &signal, 1) != 1 { disconnect() }
    }

    private static func readReceipt(_ reader: Int32, until deadline: ContinuousClock.Instant) -> InputCleanup {
        guard reader >= 0 else { return .missing }
        defer { Darwin.close(reader) }
        var descriptor = pollfd(fd: reader, events: Int16(POLLIN), revents: 0)
        while ContinuousClock.now < deadline {
            let remaining = ContinuousClock.now.duration(to: deadline).components.attoseconds
            let timeout = Int32(max(1, remaining / 1_000_000_000_000_000 + 1))
            let ready = Darwin.poll(&descriptor, 1, timeout)
            if ready < 0 && errno == EINTR { continue }
            guard ready > 0, ContinuousClock.now <= deadline else { return .missing }
            var bytes = [UInt8](repeating: 0, count: 2)
            guard Darwin.read(reader, &bytes, bytes.count) == 1 else { return .missing }
            return InputCleanup(rawValue: bytes[0]) ?? .missing
        }
        return .missing
    }

    func afterCleanup(_ deliver: @escaping @MainActor () -> Void) {
        delivery.async { DispatchQueue.main.async { deliver() } }
    }

    func close() {
        lock.lock()
        defer { lock.unlock() }
        if socket >= 0 { disconnect() }
    }

    // EOF is an unconditional revocation, even under back pressure.
    private func disconnect() {
        // A duplicate descriptor may still be waiting for the receipt.
        Darwin.shutdown(socket, SHUT_WR)
        Darwin.close(socket)
        socket = -1
    }

    deinit { close() }
}

// Confine process and reader state to one serial queue. Writes can block on
// a full pipe, so they have their own queue and never hold up cancellation.
private final class DesktopCall {
    let interrupt: TaskInterrupt?
    private let queue = DispatchQueue(label: "flow.desktop.call")
    private let writer = DispatchQueue(label: "flow.desktop.stdin")
    private let process = Process()
    private let input = Pipe()
    private let output = Pipe()
    private var reader: DispatchSourceRead?
    private var buffer = Data()
    private var ended = false
    private let deliver: @MainActor (DesktopCall, DesktopEvent) -> Void

    init(interrupt: TaskInterrupt?, deliver: @escaping @MainActor (DesktopCall, DesktopEvent) -> Void) {
        self.interrupt = interrupt
        self.deliver = deliver
    }

    func start(_ executable: URL, _ request: [String: Any]) {
        queue.async { [self] in
            defer { try? interrupt?.peer.close() }
            process.executableURL = executable
            process.arguments = ["desktop"]
            #if FLOW_COMPUTER_PLANS
            // Select the planned helper route independently of the wire
            // version. A damaged request must never start a legacy task.
            if let op = request["op"] as? String, PlannedTaskOp(rawValue: op) != nil {
                process.arguments?.append("--plans-only")
            }
            #endif
            process.standardInput = input
            process.standardOutput = output
            process.standardError = interrupt?.peer ?? FileHandle.nullDevice
            process.environment = desktopEnvironment()

            let stdin = input.fileHandleForWriting.fileDescriptor
            let stdout = output.fileHandleForReading.fileDescriptor
            guard fcntl(stdin, F_SETNOSIGPIPE, 1) == 0,
                  fcntl(stdout, F_SETFL, O_NONBLOCK) == 0 else {
                return fail("Could not prepare the Flow connection.")
            }
            process.terminationHandler = { [weak self] _ in
                self?.queue.async { [weak self] in
                    // The child may have exited before the first read callback.
                    self?.drain()
                    self?.fail("Flow exited without a result.")
                }
            }
            do {
                try process.run()
            } catch {
                return fail("Could not start the bundled Flow executable.")
            }
            let source = DispatchSource.makeReadSource(fileDescriptor: stdout, queue: queue)
            source.setEventHandler { [weak self] in self?.drain() }
            source.setCancelHandler { [output] in try? output.fileHandleForReading.close() }
            reader = source
            source.activate()
            write(request)
        }
    }

    func send(_ message: [String: Any]) {
        queue.async { [self] in write(message) }
    }

    func cancel() {
        interrupt?.close()
        queue.async { [self] in finish(terminate: true) }
    }

    private func write(_ message: [String: Any]) {
        guard !ended else { return }
        writer.async { [self] in
            guard JSONSerialization.isValidJSONObject(message),
                  var data = try? JSONSerialization.data(withJSONObject: message),
                  data.count < 2 * 1024 * 1024 else {
                return queue.async { [self] in fail("Invalid or oversized Flow request.") }
            }
            data.append(10)
            do {
                try input.fileHandleForWriting.write(contentsOf: data)
            } catch {
                queue.async { [self] in
                    drain()
                    fail("Could not send the request to Flow.")
                }
            }
        }
    }

    private func drain() {
        var bytes = [UInt8](repeating: 0, count: 16384)
        while !ended {
            let count = Darwin.read(output.fileHandleForReading.fileDescriptor, &bytes, bytes.count)
            if count < 0 && errno == EINTR { continue }
            if count < 0 && errno == EAGAIN { return }
            guard count > 0 else { return fail("Flow closed the connection without a result.") }
            for part in bytes.prefix(count).split(separator: 10, omittingEmptySubsequences: false) {
                buffer.append(contentsOf: part)
                guard buffer.count <= 16 * 1024 * 1024 else {
                    return fail("Flow sent an oversized response.")
                }
                if part.endIndex == count { break }
                guard let message = try? JSONDecoder().decode(DesktopEvent.self, from: buffer) else {
                    return fail("Flow sent an invalid response.")
                }
                buffer.removeAll(keepingCapacity: true)
                publish(message)
                if message.event.terminal { return finish(terminate: false) }
            }
        }
    }

    private func fail(_ text: String) {
        guard !ended else { return }
        finish(terminate: true)
        publish(DesktopEvent(event: .error, text: text))
    }

    private func publish(_ message: DesktopEvent) {
        if let interrupt {
            interrupt.afterCleanup { [self] in deliver(self, message) }
        } else {
            DispatchQueue.main.async { [self] in deliver(self, message) }
        }
    }

    private func finish(terminate: Bool) {
        guard !ended else { return }
        ended = true
        interrupt?.close()
        if terminate && process.isRunning {
            if interrupt != nil {
                // Let Rust release held inputs after EOF before escalating.
                queue.asyncAfter(deadline: .now() + .milliseconds(300)) { [process] in
                    if process.isRunning { process.terminate() }
                }
            } else { process.terminate() }
        }
        writer.async { [input] in try? input.fileHandleForWriting.close() }
        reader?.cancel()
    }
}
