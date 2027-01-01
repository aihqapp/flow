import Foundation

// Run on an unlocked Mac. Only blank tabs and local test pages are approved.
@main @MainActor
enum BrowserTests {
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ message: String) { description = message }
    }

    static func expect(_ task: FlowTask, _ expected: FlowTask.Stage, containing text: String? = nil) async throws {
        let end = ContinuousClock.now + .seconds(12)
        repeat {
            if task.stage == expected {
                if let text, !(task.status + (task.actions.first?.details ?? "")).contains(text) {
                    throw Failure("Browser response did not include \(text)")
                }
                return
            }
            if task.stage != .working && task.stage != .stopping {
                throw Failure("Unexpected stage \(task.stage.rawValue) while waiting for \(expected.rawValue)")
            }
            try await Task.sleep(for: .milliseconds(30))
        } while ContinuousClock.now < end
        throw Failure("Timed out waiting for \(expected.rawValue)")
    }

    static func run() async throws {
        guard CommandLine.arguments.count == 3, let port = UInt16(CommandLine.arguments[2]), port > 0 else {
            throw Failure("Pass the Flow executable and the test server port")
        }
        let executable = URL(fileURLWithPath: CommandLine.arguments[1])
        var options = TaskOptions()
        options.browser = true
        options.planner = .offline
        let origin = "http://127.0.0.1:\(port)"
        let task = FlowTask(goal: "Open \(origin)/first, then open \(origin)/second", target: .browser,
                            options: options, targets: Targets(runningApps: { [] }),
                            controller: executable, identity: "", runtime: Bridge(executable: executable))
        defer { task.shutdown() }
        task.start()
        try await expect(task, .approval)
        guard task.plan?.review?.rows.count == 2 else { throw Failure("Missing two-step review") }
        task.respond(.approve, prompt: task.promptID)
        try await expect(task, .finished)
        guard task.outcome == "verified", task.receipts.map(\.outcome) == ["verified", "verified"] else {
            throw Failure("Both browser destinations must verify")
        }
        try await commands(executable)
    }

    static func commands(_ executable: URL) async throws {
        var options = TaskOptions()
        options.browser = true
        options.planner = .offline
        let task = FlowTask(goal: "Private browser commands", target: .browser, options: options,
                            targets: Targets(runningApps: { [] }), controller: executable, identity: "",
                            runtime: Bridge(executable: executable), browserSession: true)
        defer { task.shutdown() }
        task.start()
        try await expect(task, .question, containing: "Browser session")
        task.respond(.answer, text: "New tab then list tabs", prompt: task.promptID)
        try await expect(task, .approval, containing: "new tab at \"about:blank\"")
        let first = task.promptID
        task.respond(.pause, prompt: first)
        try await expect(task, .paused, containing: "Paused")
        task.respond(.resume)
        try await expect(task, .approval, containing: "new tab at \"about:blank\"")
        task.respond(.approve, prompt: first)
        guard task.stage == .approval, task.promptID != first else { throw Failure("Stale approval accepted") }
        task.respond(.approve, prompt: task.promptID)
        try await expect(task, .question, containing: "2 (selected)")
        task.respond(.answer, text: "Switch tab 1", prompt: task.promptID)
        try await expect(task, .approval, containing: "Switch to tab 1")
        task.respond(.approve, prompt: task.promptID)
        try await expect(task, .question, containing: "Browser session")
        for operation in ["Undo last", "Redo"] {
            task.respond(.answer, text: operation, prompt: task.promptID)
            try await expect(task, .approval, containing: "Switch to tab")
            guard task.actions.first?.name == operation else { throw Failure("Wrong operation") }
            task.respond(.approve, prompt: task.promptID)
            try await expect(task, .question, containing: "Browser session")
        }
        task.respond(.answer, text: "Finish", prompt: task.promptID)
        try await expect(task, .finished, containing: "Temporary browser closed")
    }

    static func main() async {
        do {
            try await run()
            print("Browser model and bridge passed")
        } catch {
            print(error)
            exit(1)
        }
    }
}
