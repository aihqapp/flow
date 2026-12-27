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
        case "watch":
            precondition(Set(input.keys) == ["op", "controller", "identity", "pid", "text"])
            precondition((input["controller"] as! String).hasSuffix("/Contents/MacOS/flow-control"))
            precondition(input["identity"] as? String == "verified")
            precondition(input["pid"] as! Int > 0)
            try emit(["event": "progress", "text": "Monitoring"])
            switch input["text"] as? String {
            case "changes": _ = readLine()
            case "Build complete": try emit(["event": "result", "text": "Found it"])
            case "closed": try emit(["event": "error", "text": "Window closed"])
            case "expired": try emit(["event": "cancelled", "text": "Expired"])
            default: preconditionFailure("unexpected watch condition")
            }
        case "computer":
            precondition((input["controller"] as! String).hasSuffix("/Contents/MacOS/flow-control"))
            precondition(input["identity"] as? String == "verified")
            precondition(input["pid"] as! Int > 0)
            try emit(["event": "preview", "steps": ["Press Blue"], "index": 0,
                      "text": "Press Blue?", "token": "button"])
            let approval = try request()
            precondition(approval["op"] as? String == "approve" && approval["token"] as? String == "button")
            try emit(["event": "result", "text": "Pressed Blue"])
        case "controls", "start":
            precondition((input["controller"] as! String).hasSuffix("/Contents/MacOS/flow-control"))
            precondition(input["identity"] as? String == "verified")
            precondition(input["pid"] as! Int > 0)
            if input["op"] as? String == "controls" {
                try emit(["event": "controls", "controls": [
                    ["ref": "c2", "name": "Blue", "role": "button",
                     "bounds": ["x": -100, "y": 25.5, "width": 50, "height": 30]],
                    ["ref": "c3", "name": "Green", "role": "button"]]])
                return
            }
            let goal = input["text"] as! String
            let local = goal == "local test"
            precondition(input["provider"] as? String == (local ? "local:1234/test" : "offline"))
            precondition(input["allow_switch"] as? Bool == local)
            precondition(input["vision"] as? Bool == local)
            if goal == "late result" {
                try emit(["event": "progress", "text": "Verifying"])
                let stop = try request()
                precondition(stop["op"] as? String == "cancel")
                try emit(["event": "result", "text": "Confirmed"])
                return
            }
            if goal == "invalid batch" {
                let action = ["name": "press", "details": "Blue"]
                try emit(["event": "approval", "token": "bad", "text": "Approve?", "actions": [action, action]])
                return
            }
            precondition(local || goal == "Click control c2 Blue")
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
            precondition((input["controller"] as! String).hasSuffix("/Contents/MacOS/flow-control"))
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
        // This helper waits on a private pipe and never opens or lists real windows.
        let targets = Targets(practiceExecutable: URL(fileURLWithPath: "/bin/cat"), runningApps: { [] })
        let model = VoiceModel(executable: executable, defaults: prefs, targets: targets)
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
        try await wait { !model.connecting }
        precondition(model.controller?.lastPathComponent == "flow-control" && !model.ready)
        precondition(model.computerMode == .tasks)
        model.selectComputerMode(.buttons)
        precondition(!model.ready)
        model.selectComputerMode(.tasks)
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

        model.selectMode(.computer)
        try await wait { !model.connecting }
        model.practice()
        precondition(model.ready && model.target?.isPractice == true)
        model.options = TaskOptions(planner: .codex, vision: true)
        model.draft = "Untouched"
        for condition in ["   ", String(repeating: "x", count: 513), "changes", "Build complete ", "closed", "expired"] {
            model.watchText = condition
            model.startWatch()
        }
        try await wait {
            model.matchedCount == 1 && model.watches.first?.state == .stopped
                && model.watches[1].state == .failed && model.watches.last?.status == "Monitoring"
        }
        precondition(model.watches.count == 4 && model.draft == "Untouched" && model.idle)
        model.clearFinishedWatches()
        precondition(model.watches.count == 1 && model.matchedCount == 0)
        let background = model.watches[0].id
        model.selectMode(.ask)
        model.openChat(nil)
        model.draft = "Another question"
        model.submit()
        try await wait { model.idle }
        precondition(model.turns.last?.question == "Another question" && model.watches[0].state == .watching)
        model.selectMode(.computer)
        try await wait { !model.connecting }
        model.options = TaskOptions()
        model.selectComputerMode(.buttons)
        model.draft = "Click Blue"
        model.submit()
        try await wait { model.phase == .reviewing }
        model.review(.approve, id: model.reviewID)
        try await wait { model.idle }
        precondition(model.result == "Pressed Blue")
        model.selectComputerMode(.tasks)
        model.listControls()
        try await wait { model.showControls }
        model.draftControl(WindowControl(ref: "c1", name: "Red then click Green", role: "button"))
        precondition(model.draft.isEmpty && !model.showControls)
        model.listControls()
        try await wait { model.showControls }
        precondition(model.controls[0].bounds?.x == -100 && model.controls[1].bounds == nil)
        model.draftControl(model.controls[0])
        precondition(model.draft == "Click control c2 Blue" && model.task == nil)
        model.submit()
        let discarded = model.task!
        model.cancel()
        discarded.start()
        precondition(model.idle && model.task == nil && discarded.stage == .failed)
        for cancel in [false, true] {
            if cancel {
                model.options = TaskOptions(planner: .local, localModel: "1234/test", vision: true, allowSwitch: true)
                model.draft = "local test"
            }
            model.submit()
            let task = model.task!
            precondition(task.stage == .review)
            task.start()
            task.start()
            try await wait { task.status == "Planning" }
            if !cancel {
                model.stopWatch(background)
                precondition(model.watches[0].state == .stopped && task.stage == .working)
                model.removeWatch(background)
                precondition(model.watches.isEmpty)
            }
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
            model.dismissTask()
            precondition(model.idle && !model.options.allowSwitch && !model.options.vision)
        }
        model.options = TaskOptions()
        model.draft = "late result"
        model.submit()
        let late = model.task!
        late.start()
        try await wait { late.status == "Verifying" }
        late.stop()
        try await wait { late.stage == .failed }
        precondition(late.status.contains("may already have run"))
        model.dismissTask()
        model.options = TaskOptions(planner: .local, localModel: "0/test")
        model.draft = "invalid batch"
        model.submit()
        precondition(model.idle && model.task == nil && !model.error.isEmpty)
        model.options = TaskOptions()
        model.submit()
        model.task!.start()
        try await wait { model.task?.stage == .failed }
        precondition(model.task!.status.contains("Unexpected"))
        model.dismissTask()
        model.watchText = "changes"
        model.startWatch()
        try await wait { model.watches.first?.status == "Monitoring" }
        model.draft = "Click Blue"
        model.submit()
        targets.stopPractice()
        model.task!.start()
        precondition(model.task?.stage == .failed)
        model.shutdown()
        precondition(model.watches.isEmpty)
        print("Voice model tests passed")
    }
}
