import Foundation

// Two independent desktop helpers, one task and one voice session. The
// test peer only responds to explicit turns, so no real mic is opened.
@main
enum ListenTests {
    static func peer() throws {
        func input() throws -> [String: Any] {
            try JSONSerialization.jsonObject(with: Data((readLine() ?? "").utf8)) as! [String: Any]
        }
        func send(_ event: String, _ fields: [String: Any] = [:]) throws {
            var data = try JSONSerialization.data(withJSONObject: fields.merging(["event": event]) { _, v in v })
            data.append(10)
            FileHandle.standardOutput.write(data)
        }
        let first = try input()
        switch first["op"] as? String {
        case "controller": try send("ready", ["identity": "test"])
        case "listen":
            try send("recording")
            var replies = [["text": "Blue"], ["text": "Approve!"], ["token": "pauseTask"],
                           ["text": "Click Green"], ["text": "Yes"], ["token": "stopTask"]]
            while true {
                let request = try input()
                switch request["op"] as? String {
                case "pause": try send("paused")
                case "resume": try send("recording")
                case "finish":
                    try send("transcribing")
                    let item = replies.removeFirst()
                    if replies.isEmpty { return try send("result", item) }
                    try send("progress", item)
                    try send("recording")
                default: preconditionFailure()
                }
            }
        case "start":
            try send("approval", ["text": "Press Blue?", "token": "1",
                                  "actions": [["name": "press", "details": "Blue"]]])
            if first["text"] as? String == "Stop test" {
                let stop = try input()
                precondition(stop["op"] as? String == "cancel")
                return try send("cancelled", ["text": "Stopped at approval"])
            }
            let pause = try input()
            precondition(pause["op"] as? String == "pause")
            try send("progress", ["paused": true])
            let updated = try input()
            precondition(updated["op"] as? String == "resume" && updated["text"] as? String == "Click Green")
            try send("question", ["text": "Green?", "token": "2"])
            let answer = try input()
            precondition(answer["op"] as? String == "answer" && answer["text"] as? String == "Yes")
            try send("progress", ["text": "Planning"])
            let stop = try input()
            precondition(stop["op"] as? String == "cancel")
            try send("cancelled")
        default: preconditionFailure()
        }
    }

    @MainActor static func wait(_ check: () -> Bool) async throws {
        for _ in 0..<500 {
            if check() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        preconditionFailure("Listener timed out")
    }

    @MainActor static func main() async throws {
        if CommandLine.arguments.dropFirst().first == "desktop" { return try peer() }
        let executable = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
        let targets = Targets(practiceExecutable: URL(fileURLWithPath: "/bin/cat"), runningApps: { [] })
        let domain = "app.aihq.flow.test." + UUID().uuidString
        let prefs = UserDefaults(suiteName: domain)!
        defer { prefs.removePersistentDomain(forName: domain) }
        let model = VoiceModel(executable: executable, defaults: prefs, targets: targets)
        let helper = CommandLine.arguments.dropFirst().first
        if helper != nil {
            precondition(ProcessInfo.processInfo.environment["FLOW_ENGINE_DIR"] != nil)
        }
        let listener = ContinuousListener(executable: helper.map { URL(fileURLWithPath: $0) } ?? executable)
        // The Rust integration drives silence detection. The standalone
        // Swift peer advances only on a manual end-of-turn.
        func turn() {
            if helper == nil { listener.finishTurn() }
        }
        defer { listener.stop(); model.shutdown() }
        listener.start(model)
        precondition(!listener.active)
        model.selectMode(.computer)
        try await wait { !model.connecting }
        model.practice()
        model.draft = "Click"
        listener.start(model)
        try await wait { listener.state == .listening }
        listener.pause()
        try await wait { listener.state == .paused }
        listener.resume()
        try await wait { listener.state == .listening }
        turn()
        try await wait { listener.state == .listening && model.draft == "Click Blue" }
        precondition(model.task == nil)
        model.submit()
        let task = model.task!
        task.start()
        try await wait { task.stage == .approval }
        if helper != nil { try await wait { listener.holding } }
        turn()
        try await wait { listener.state == .listening && listener.reply == "Approve!" }
        let old = task.promptID
        listener.submit(.approve, old, listener.reply)
        precondition(task.stage == .approval && listener.reply == "Approve!")
        listener.reply = ""
        turn()
        try await wait { listener.state == .listening && task.stage == .paused }
        turn()
        try await wait { listener.state == .listening && listener.reply == "Click Green" }
        listener.submit(.resume, task.promptID, listener.reply)
        try await wait { task.stage == .question }
        turn()
        try await wait { listener.state == .listening && listener.reply == "Yes" }
        listener.submit(.answer, old, listener.reply)
        precondition(task.stage == .question && listener.reply == "Yes")
        listener.submit(.answer, task.promptID, listener.reply)
        try await wait { task.stage == .working && task.status == "Planning" }
        turn()
        try await wait { !listener.active && task.stage == .failed }
        precondition(listener.error.isEmpty && listener.reply.isEmpty)
        if helper != nil {
            model.dismissTask()
            model.draft = "Stop test"
            model.submit()
            let pending = model.task!
            pending.start()
            try await wait { pending.stage == .approval }
            listener.start(model)
            try await wait { listener.holding && pending.stage == .approval }
            try await wait { !listener.active && pending.stage == .failed }
            precondition(pending.status == "Stopped at approval")
        }
        print("Continuous listening, review, follow-up and stop passed.")
    }
}
