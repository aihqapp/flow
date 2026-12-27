import Foundation

// Run on an unlocked Mac. Only about:blank tabs are approved.
@main @MainActor
enum BrowserTests {
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ message: String) { description = message }
    }

    static func expect(_ task: FlowTask, _ expected: FlowTask.Stage, containing text: String) async throws {
        let end = ContinuousClock.now + .seconds(12)
        repeat {
            if task.stage == expected {
                guard (task.status + (task.actions.first?.details ?? "")).contains(text) else {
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
        guard CommandLine.arguments.count == 2 else { throw Failure("Pass the path to Flow's Rust executable") }
        let executable = URL(fileURLWithPath: CommandLine.arguments[1])
        var options = TaskOptions()
        options.browser = true
        let task = FlowTask(goal: "New tab then list tabs", target: .browser, options: options,
                            targets: Targets(runningApps: { [] }), controller: executable, identity: "",
                            runtime: Bridge(executable: executable))
        defer { task.shutdown() }
        guard task.stage == .review else { throw Failure("Missing browser review") }
        task.start()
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
