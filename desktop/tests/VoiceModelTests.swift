import Foundation

// This executable also serves as a disposable JSONL peer. No desktop or account required.
@main
enum VoiceModelTests {
    static func fixture() throws {
        func emit(_ message: [String: Any]) throws {
            var data = try JSONSerialization.data(withJSONObject: message)
            data.append(10)
            FileHandle.standardOutput.write(data)
        }
        func request() throws -> [String: Any] {
            let data = Data((readLine() ?? "").utf8)
            return try JSONSerialization.jsonObject(with: data) as! [String: Any]
        }
        let input = try request()
        switch input["op"] as? String {
        case "status":
            try emit(["event": "status", "capture": true, "version": "test"])
        case "list":
            let repo = input["repo"] as! String
            if repo.hasSuffix("invalid") {
                try emit(["event": "error", "text": "Select a Git worktree"])
            } else {
                try emit(["event": "list", "key": repo, "threads": ["review": "existing"]])
            }
        case "history":
            precondition(input["repo"] as? String == input["key"] as? String)
            precondition(input["expected"] as? String == "existing")
            precondition(input["conversation"] as? String == "review")
            let offset = input["offset"] as! Int
            if offset == 0 {
                try emit(["event": "history", "thread": "existing", "next": 1,
                          "turns": [["question": "first", "answer": "one"]]])
            } else {
                precondition(offset == 1)
                let changed = (input["repo"] as! String).hasSuffix("changed")
                try emit(["event": "history", "thread": changed ? "other" : "existing",
                          "turns": [["question": "second", "answer": "two"]]])
            }
        case "start":
            precondition(input["text"] as? String == "test task")
            try emit(["event": "progress", "steps": ["inspect"], "text": "Planning"])
            let pause = try request()
            precondition(pause["op"] as? String == "pause")
            try emit(["event": "progress", "steps": ["inspect"], "paused": true])
            let resume = try request()
            precondition(resume["op"] as? String == "resume" && resume["text"] as? String == "continue")
            try emit(["event": "question", "token": "q1", "text": "Which?"])
            let answer = try request()
            precondition(answer["op"] as? String == "answer" && answer["token"] as? String == "q1"
                         && answer["text"] as? String == "first")
            for token in ["a1", "a2"] {
                try emit(["event": "approval", "token": token, "text": "Do it?",
                          "actions": [["name": "press", "details": "Blue"]]])
                let decision = try request()
                if decision["op"] as? String == "cancel" {
                    try emit(["event": "cancelled", "text": "Stopped"])
                    return
                }
                precondition(decision["op"] as? String == (token == "a1" ? "deny" : "approve"))
                precondition(decision["token"] as? String == token)
            }
            try emit(["event": "result", "text": "Confirmed"])
        case "ask":
            precondition(input["repo"] as? String == input["key"] as? String)
            precondition(input["trust"] as? Bool == true)
            let question = input["text"] as! String
            let name = input["conversation"] as! String
            if name == "review" {
                precondition(input["expected"] as? String == "existing")
            } else { precondition(input["expected"] == nil) }
            if question == "slow" { sleep(3) }
            if question == "fail" {
                try emit(["event": "error", "text": "Failed"])
            } else {
                try emit(["event": "answer", "text": name + " " + question, "thread": name == "review" ? "existing" : "created"])
            }
        case "record":
            try emit(["event": "recording"])
            guard let line = readLine(), line.contains("finish") else { return }
            try emit(["event": "transcribing"])
            try emit(["event": "transcript", "text": "recorded words"])
        case "controller":
            try emit(["event": "ready", "identity": "verified"])
        default:
            preconditionFailure("unexpected request")
        }
    }

    @MainActor
    static func wait(_ predicate: () -> Bool) async throws {
        for _ in 0..<500 {
            if predicate() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        preconditionFailure("timed out waiting for desktop state")
    }

    @MainActor static func main() async throws {
        if CommandLine.arguments.dropFirst().first == "desktop" { try fixture(); return }
        if CommandLine.arguments.dropFirst().first == "runtime" {
            let model = VoiceModel()
            defer { model.shutdown() }
            model.selectMode(.computer)
            model.selectComputerMode(.tasks)
            model.selectEngine(URL(fileURLWithPath: CommandLine.arguments[2]))
            model.draft = "approval"
            model.submit()
            guard let task = model.task, task.stage == .review else { exit(1) }
            task.start()
            try await wait { task.stage == .approval || task.stage == .failed }
            guard task.stage == .approval else {
                print(task.status)
                exit(2)
            }
            task.respond(.approve, prompt: task.promptID)
            try await wait { task.stage == .question }
            task.respond(.answer, text: "Yes", prompt: task.promptID)
            try await wait { task.stage == .finished }
            precondition(task.status == "Verified")
            return
        }
        let domain = "app.aihq.flow.test." + UUID().uuidString
        let prefs = UserDefaults(suiteName: domain)!
        defer { prefs.removePersistentDomain(forName: domain) }
        let executable = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
        let model = VoiceModel(executable: executable, defaults: prefs)
        defer { model.shutdown() }
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        model.launch()
        model.record()
        precondition(model.idle && !model.ready)
        model.selectProject(root)
        try await wait { !model.loading && !model.checking }
        precondition(model.hexVersion == "test" && model.names == ["review"])
        model.openChat("review")
        precondition(model.phase == .restoring)
        model.record()
        try await wait { model.idle }
        precondition(model.turns.map(\.question) == ["first", "second"])
        precondition(model.turns.map(\.answer) == ["one", "two"])
        model.draft = "prefix"
        model.record()
        try await wait { model.phase == .recording }
        model.selectMode(.computer)
        precondition(model.mode == .ask)
        model.finish()
        try await wait { model.idle }
        precondition(model.draft == "prefix recorded words" && model.turns.count == 2)
        model.draft += " edited"
        model.submit()
        model.submit()
        try await wait { model.idle }
        precondition(model.turns.count == 3 && model.turns[2].answer == "review prefix recorded words edited")
        model.openChat(nil)
        model.draft = "separate"
        model.submit()
        try await wait { model.idle }
        precondition(model.conversation?.hasPrefix("voice-") == true && model.turns.count == 1)
        model.openChat("review")
        try await wait { model.idle }
        precondition(model.turns.first?.question == "first")
        model.draft = "slow"
        model.submit()
        model.cancel()
        model.draft = "fail"
        model.submit()
        try await wait { model.idle }
        precondition(model.draft == "fail" && model.error == "Failed" && model.turns.count == 2)
        model.record()
        try await wait { model.phase == .recording }
        model.cancel()
        precondition(model.draft == "fail")
        model.selectMode(.computer)
        precondition(model.draft.isEmpty && !model.ready)
        model.connect(executable)
        try await wait { !model.connecting }
        precondition(model.controller == executable && !model.ready)
        model.selectMode(.ask)
        precondition(model.draft == "fail")
        model.selectProject(root.appending(path: "second"))
        try await wait { !model.loading }
        precondition(model.draft.isEmpty && model.conversation == nil && model.turns.isEmpty)
        let next = VoiceModel(executable: executable, defaults: prefs)
        next.launch()
        try await wait { !next.loading }
        precondition(next.project == model.project && next.names.contains("review"))
        next.openChat("review")
        try await wait { next.idle }
        precondition(next.turns.map(\.answer) == ["one", "two"])
        next.selectProject(root.appending(path: "changed"))
        try await wait { !next.loading }
        next.openChat("review")
        try await wait { next.idle }
        precondition(next.historyUnavailable && !next.ready && next.turns.isEmpty)
        next.openChat(nil)
        precondition(next.ready)
        next.shutdown()

        for cancel in [false, true] {
            let task = FlowTask(goal: "test task", location: root) { Bridge(executable: executable) }
            precondition(task.stage == .review)
            task.start()
            task.start()
            try await wait { task.status == "Planning" }
            task.respond(.pause)
            try await wait { task.stage == .paused }
            task.respond(.resume, text: "continue")
            try await wait { task.stage == .question }
            task.respond(.answer, text: "first", prompt: task.promptID)
            try await wait { task.stage == .approval }
            let id = task.promptID
            task.respond(.deny, prompt: id)
            try await wait { task.stage == .approval && task.promptID != id }
            task.respond(.approve, prompt: id)
            precondition(task.stage == .approval)
            if cancel {
                task.stop()
                try await wait { task.stage == .failed }
                precondition(task.status == "Stopped")
            } else {
                task.respond(.approve, prompt: task.promptID)
                try await wait { task.stage == .finished }
                precondition(task.status == "Confirmed")
            }
            task.shutdown()
        }
        print("Voice model tests passed")
    }
}
