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
        case recording, transcribing, preview, paused, progress, question, approval
        case controls, status, list, history, deleted, answer, transcript, ready, result, cancelled, error, providers

        var terminal: Bool {
            switch self {
            case .recording, .transcribing, .preview, .paused, .progress, .question, .approval: return false
            case .controls, .status, .list, .history, .deleted, .answer, .transcript, .ready, .result, .cancelled, .error, .providers: return true
            }
        }
    }

    let event: Kind
    var stage: String?
    var activity: Activity?
    var selected: String?
    var providers: [AIProvider]?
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
}

@MainActor
final class Bridge {
    private let executable: URL
    private var active: DesktopCall?

    init(executable: URL? = nil) {
        self.executable = executable ?? Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/flow")
    }

    func start(_ request: [String: Any], receive: @escaping @MainActor (DesktopEvent) -> Void) {
        cancel()
        let call = DesktopCall { [weak self] source, message in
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

    func cancel() {
        active?.cancel()
        active = nil
    }

    deinit { active?.cancel() }
}

// Confine process and reader state to one serial queue. Writes can block on
// a full pipe, so they have their own queue and never hold up cancellation.
private final class DesktopCall {
    private let queue = DispatchQueue(label: "flow.desktop.call")
    private let writer = DispatchQueue(label: "flow.desktop.stdin")
    private let process = Process()
    private let input = Pipe()
    private let output = Pipe()
    private var reader: DispatchSourceRead?
    private var buffer = Data()
    private var ended = false
    private let deliver: @MainActor (DesktopCall, DesktopEvent) -> Void

    init(deliver: @escaping @MainActor (DesktopCall, DesktopEvent) -> Void) {
        self.deliver = deliver
    }

    func start(_ executable: URL, _ request: [String: Any]) {
        queue.async { [self] in
            process.executableURL = executable
            process.arguments = ["desktop"]
            process.standardInput = input
            process.standardOutput = output
            process.standardError = FileHandle.nullDevice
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
                DispatchQueue.main.async { [self] in deliver(self, message) }
                if message.event.terminal { return finish(terminate: false) }
            }
        }
    }

    private func fail(_ text: String) {
        guard !ended else { return }
        finish(terminate: true)
        DispatchQueue.main.async { [self] in deliver(self, DesktopEvent(event: .error, text: text)) }
    }

    private func finish(terminate: Bool) {
        guard !ended else { return }
        ended = true
        if terminate && process.isRunning { process.terminate() }
        writer.async { [input] in try? input.fileHandleForWriting.close() }
        reader?.cancel()
    }
}
