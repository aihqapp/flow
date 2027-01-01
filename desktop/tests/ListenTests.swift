import Foundation

// Two independent desktop helpers, one task and one voice session. The
// test peer only responds to explicit turns, so no real mic is opened.
@main
enum ListenTests: PlanFixture {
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
            precondition(first["protocol"] as? Int == 2)
            try emit(prompt())
            let stopAtApproval = first["text"] as? String == "Stop test"
            interrupted()
            let operation = try request()
            if operation["op"] as? String == "pause" {
                try send("progress", ["paused": true, "session": "run", "revision": 1,
                                      "total": 2, "receipts": []])
                let next = try request(stopAtApproval ? "cancel" : "replan")
                if !stopAtApproval {
                    precondition(next["text"] as? String == "Click Green")
                    try emit(prompt(2, revision: 2))
                    interrupted()
                    _ = try request("pause")
                    try send("progress", ["paused": true, "session": "run", "revision": 2,
                                          "total": 2, "receipts": []])
                    _ = try request("cancel")
                }
            } else {
                precondition(stopAtApproval && operation["op"] as? String == "cancel")
            }
            try send("cancelled", ["session": "run", "revision": stopAtApproval ? 1 : 2,
                                   "total": 2, "receipts": [], "outcome": "cancelled",
                                   "text": stopAtApproval ? "Stopped at approval" : "Stopped"])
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
        try await wait { task.stage == .approval }
        let old = task.promptID
        turn()
        try await wait { listener.state == .listening && listener.reply == "Approve!" && task.readyForCorrection }
        listener.submit(.approve, old, listener.reply)
        precondition(task.stage == .paused && listener.reply == "Approve!" && task.receipts.isEmpty)
        listener.reply = ""
        turn()
        try await wait { listener.state == .listening && task.readyForCorrection }
        turn()
        try await wait { listener.state == .listening && listener.reply == "Click Green" }
        listener.submit(.resume, old, listener.reply)
        precondition(task.stage == .paused && listener.reply == "Click Green")
        listener.submit(.resume, task.promptID, listener.reply)
        try await wait { task.stage == .approval && task.plan?.revision == 2 }
        turn()
        try await wait { listener.state == .listening && listener.reply == "Yes" && task.readyForCorrection }
        precondition(task.receipts.isEmpty)
        listener.reply = ""
        turn()
        try await wait { !listener.active && task.stage == .failed }
        precondition(listener.error.isEmpty && listener.reply.isEmpty)
        if helper != nil {
            model.dismissTask()
            model.draft = "Stop test"
            model.submit()
            let pending = model.task!
            try await wait { pending.stage == .approval }
            listener.start(model)
            try await wait { !listener.active && pending.stage == .failed }
            precondition(pending.status == "Stopped at approval")
        }
        print("Continuous listening, review, follow-up and stop passed.")
    }
}
