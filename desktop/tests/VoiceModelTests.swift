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
        model.draft = "prefix"
        model.record()
        try await wait { model.phase == .recording }
        model.selectMode(.computer)
        precondition(model.mode == .ask)
        model.finish()
        try await wait { model.idle }
        precondition(model.draft == "prefix recorded words" && model.turns.isEmpty)
        model.draft += " edited"
        model.submit()
        model.submit()
        try await wait { model.idle }
        precondition(model.turns.count == 1 && model.turns[0].answer == "review prefix recorded words edited")
        model.openChat(nil)
        model.draft = "separate"
        model.submit()
        try await wait { model.idle }
        precondition(model.conversation?.hasPrefix("voice-") == true && model.turns.count == 1)
        model.openChat("review")
        precondition(model.turns.first?.question == "prefix recorded words edited")
        model.draft = "slow"
        model.submit()
        model.cancel()
        model.draft = "fail"
        model.submit()
        try await wait { model.idle }
        precondition(model.draft == "fail" && model.error == "Failed" && model.turns.count == 1)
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
        next.shutdown()
        print("Voice model tests passed")
    }
}
