import Combine
import Foundation

// This executable also serves as a disposable JSONL peer. No desktop or account required.
@main
enum VoiceModelTests: PlanFixture {
    static let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
    static let audience = #"{"question":"Who is this for?","recommendation":"Start with staff.","choices":["Staff","Guests"],"why":"Only staff can sign in."}"#
    static let access = #"{"question":"How should they sign in?","recommendation":"Use the existing login.","choices":["Login","Invite"],"why":"A login already exists."}"#

    static func fixture() throws {
        let input = try request()
        switch input["op"] as? String {
        case "providers":
            var effortReset = false
            var choices: [[String: Any]] = [
                ["id": "codex", "label": "Codex", "installed": true, "ask": true, "rewrite": true, "planner": true,
                 "models": ["small"], "modelLabels": ["small": "Small"], "efforts": ["low", "high"],
                 "defaultModel": "profile", "defaultEffort": "high",
                 "customModel": true, "model": "", "effort": ""],
                ["id": "kiro-cli", "label": "Kiro CLI", "installed": true, "ask": true, "rewrite": true, "planner": true,
                 "customModel": true, "model": "", "effort": ""],
                ["id": "missing", "label": "Missing", "installed": false, "ask": true, "rewrite": true, "planner": true],
                ["id": "text", "label": "Text only", "installed": true, "ask": false, "rewrite": true, "planner": false],
            ]
            for id in ["claude", "agy", "opencode", "kimi"] {
                choices.append(["id": id, "label": id, "installed": true, "ask": true, "rewrite": true, "planner": true])
            }
            if let target = input["configure"] as? String {
                precondition(Set(input.keys) == ["op", "configure", "model", "effort"])
                let index = choices.firstIndex { $0["id"] as? String == target }!
                if input["model"] as? String != "lost-reply" {
                    choices[index]["model"] = input["model"]
                    choices[index]["effort"] = input["effort"]
                    if input["model"] as? String == "no-reasoning" {
                        choices[index]["effort"] = ""
                        choices[index]["defaultEffort"] = nil
                        choices[index]["efforts"] = [String]()
                        effortReset = true
                    }
                }
            } else if let target = input["refresh"] as? String {
                precondition(Set(input.keys) == ["op", "refresh"])
                if target == "kiro-cli" {
                    try emit(["event": "error", "text": "unavailable"])
                    return
                }
            }
            try emit(["event": "providers", "selected": input["select"] as? String ?? "codex",
                      "effortReset": effortReset, "providers": choices])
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
            if (input["repo"] as! String).hasSuffix("/interview") {
                let turns: [[String: Any]] = [
                    ["question": "Plan access", "answer": audience, "grill": ["action": "start"]],
                    ["question": "Staff", "answer": access, "grill": ["action": "reply", "question": "Who is this for?"]]
                ]
                try emit(["event": "history", "thread": "existing", "turns": turns])
                return
            }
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
            precondition(input["protocol"] as? Int == 2)
            try emit(prompt())
            try decision(1, "approve")
            try emit(["event": "result", "text": "Pressed Blue and Green", "session": "run",
                      "revision": 1, "total": 2, "outcome": "verified",
                      "receipts": [["ordinal": 1, "outcome": "verified"], ["ordinal": 2, "outcome": "verified"]]])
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
            precondition(input["protocol"] as? Int == 2 && input["review_mode"] as? String == "plan")
            precondition(input["provider"] as? String == (local ? "local:1234/test" : "offline"))
            precondition(input["allow_switch"] as? Bool == local && input["vision"] as? Bool == local)
            if goal == "invalid batch" {
                let action = ["name": "press", "details": "Blue"]
                try emit(["event": "approval", "token": "bad", "text": "Approve?", "actions": [action, action]])
                return
            }
            if goal == "late result" {
                try emit(prompt())
                try decision(1, "approve")
                try emit(["event": "progress", "text": "Verifying", "session": "run", "revision": 1])
                interrupted()
                _ = try request("cancel")
                try emit(["event": "result", "text": "Confirmed", "session": "run", "revision": 1, "total": 2,
                          "outcome": "verified", "receipts": [["ordinal": 1, "outcome": "verified"],
                                                               ["ordinal": 2, "outcome": "verified"]]])
                return
            }
            precondition(local || goal == "Click Blue")
            try emit(["event": "progress", "session": "run", "revision": 1, "text": "Planning"])
            interrupted()
            _ = try request("pause")
            try emit(["event": "progress", "session": "run", "revision": 1, "paused": true])
            let resume = try request("replan")
            precondition(resume["text"] as? String == "continue")
            var question = prompt(1, "question", revision: 2)
            question["choices"] = ["first", "second"]
            try emit(question)
            let answer = try request("answer")
            precondition(answer["token"] as? String == "t1" && answer["text"] as? String == "first")
            try emit(prompt(2, revision: 2))
            try decision(2, "deny", revision: 2)
            try emit(prompt(3, revision: 3))
            if local {
                interrupted()
                _ = try request("cancel")
                try emit(["event": "cancelled", "text": "Stopped", "session": "run", "revision": 3,
                          "total": 2, "outcome": "cancelled", "receipts": []])
            } else {
                try decision(3, "approve", revision: 3)
                try emit(["event": "result", "text": "Confirmed", "session": "run", "revision": 3, "total": 2,
                          "outcome": "verified", "receipts": [["ordinal": 1, "outcome": "verified"],
                                                               ["ordinal": 2, "outcome": "verified"]]])
            }
        case "delete":
            precondition(input["repo"] as? String == input["key"] as? String)
            let expected = input["conversation"] as? String == "review" ? "existing" : "local-second"
            precondition(input["expected"] as? String == expected)
            let mismatch = (input["repo"] as! String).hasSuffix("mismatch")
            try emit(["event": "deleted", "thread": mismatch ? "another" : expected])
        case "interruption":
            let bytes = Data(base64Encoded: input["pcm"] as! String)!
            try emit(["event": "transcript", "text": String(decoding: bytes, as: UTF8.self)])
        case "ask":
            precondition(input["repo"] as? String == input["key"] as? String)
            precondition(input["trust"] as? Bool == true)
            precondition(input["progress"] as? Bool == true)
            let question = input["text"] as! String
            if (input["repo"] as! String).hasSuffix("/hands-free") {
                let id = input["provider"] as! String
                let first = question == "Question for " + id
                let thread = id == "codex" ? "created" : "local-" + id
                precondition(input["conversation"] != nil && (input["localChat"] as? Bool == true) == (id != "codex"))
                let expected = question == "slow" ? thread + "-next" : thread
                precondition(input["expected"] as? String == (first ? nil : expected))
                precondition(first || question == "Why this approach?" || question == "slow")
                let next = first || id == "codex" ? thread : expected + "-next"
                try emit(["event": "answer", "thread": next, "text": "Answer for " + id])
                return
            }
            if let step = input["grill"] as? [String: Any] {
                let local = input["provider"] as? String == "kiro-cli"
                precondition(local || input["provider"] as? String == "codex")
                precondition(input["conversation"] != nil && (input["localChat"] as? Bool == true) == local)
                if local { precondition(input["expected"] == nil) }
                else { precondition(input["expected"] as? String == "existing") }
                let reply: String
                switch step["action"] as? String {
                case "start":
                    precondition(question == "Plan access")
                    reply = audience
                case "reply":
                    let first = question == "recorded words"
                    precondition(first || question == "Invite")
                    precondition(step["question"] as? String == (first ? "Who is this for?" : "How should they sign in?"))
                    reply = first ? access : audience
                case "revise":
                    precondition(step["index"] as? Int == 0 && step["question"] as? String == "Who is this for?")
                    precondition(question == "Guests")
                    reply = access
                case "wrap":
                    precondition(question == "Wrap up")
                    reply = "## Plan\n\nInvite guests."
                default: preconditionFailure("Unexpected interview action")
                }
                try emit(["event": "answer", "thread": local ? "local-first" : "existing", "text": reply])
                return
            }
            if input["provider"] as? String == "kiro-cli" {
                if input["localChat"] as? Bool == true {
                    precondition(input["conversation"] != nil && input["annotation"] == nil)
                    let first = question == "saved"
                    if first { precondition(input["expected"] == nil) }
                    else { precondition(input["expected"] as? String == "local-first") }
                    try emit(["event": "answer", "text": "saved reply", "thread": first ? "local-first" : "local-second"])
                    return
                }
                precondition(input["conversation"] == nil && input["expected"] == nil && input["annotation"] == nil)
                try emit(["event": "progress", "stage": "running"])
                try emit(["event": "progress", "stage": "tool", "text": "private tool input"])
                try emit(["event": "progress", "stage": "unknown", "text": "private tool output"])
                if question == "keep waiting" { _ = readLine(); return }
                let counts: [String: Any] = ["command": 2, "read": 1, "search": 2, "agent": 1, "tool": 1, "last": "search"]
                try emit(["event": "progress", "stage": "reviewing", "activity": counts, "text": "private results"])
                try emit(["event": "progress", "stage": "reviewing", "activity": counts])
                if question == "active" {
                    try emit(["event": "progress", "stage": "read", "activity": counts])
                    let stale: [String: Any] = ["command": 1, "read": 0, "search": 0, "agent": 0, "tool": 0, "last": "command"]
                    try emit(["event": "progress", "stage": "reviewing", "activity": stale])
                    try emit(["event": "progress", "stage": "agent"])
                    _ = readLine()
                    return
                }
                if question == "timeout" {
                    try emit(["event": "error", "text": "Kiro CLI timed out"])
                    return
                }
                let final = counts.merging(["search": 3]) { _, new in new }
                try emit(["event": "progress", "stage": "finishing", "activity": final])
                try emit(["event": "answer", "text": "one-off " + question])
                return
            }
            precondition(input["provider"] as? String == "codex")
            let name = input["conversation"] as! String
            if name == "review" {
                precondition(input["expected"] as? String == "existing")
            } else { precondition(input["expected"] == nil) }
            if question == "existing draft\nmarked area" {
                precondition(name == "review" && input["annotation"] as? String == png)
                let activity: [String: Any] = ["command": 1, "read": 0, "search": 0, "agent": 0, "tool": 0, "last": "command"]
                try emit(["event": "progress", "stage": "reviewing", "activity": activity])
                let repo = URL(fileURLWithPath: input["repo"] as! String)
                if FileManager.default.fileExists(atPath: repo.appending(path: "offline").path) {
                    try emit(["event": "error", "text": "Codex timed out due to inactivity"])
                    return
                }
            } else { precondition(input["annotation"] == nil) }
            if question.hasPrefix("stream ") {
                precondition((input["streamSpeech"] as? Bool == true) == (question != "stream disabled"))
                try emit(["event": "speech", "text": "Your answer "])
                try emit(["event": "speech", "text": "is ready. "])
                let marker = URL(fileURLWithPath: input["repo"] as! String).appending(path: question)
                if question != "stream disabled" {
                    for _ in 0..<500 where !FileManager.default.fileExists(atPath: marker.path) { usleep(10000) }
                    precondition(FileManager.default.fileExists(atPath: marker.path))
                }
                if question == "stream failure" {
                    try emit(["event": "error", "text": "Provider unavailable"])
                    return
                }
                try emit(["event": "speech", "text": "Read this next. "])
                try emit(["event": "answer", "thread": "existing", "text": "Your answer is ready. Read this next."])
                return
            }
            if question == "slow" { sleep(3) }
            if question == "fail" {
                try emit(["event": "error", "text": "Failed"])
            } else {
                let reply = question == "code only" ? "~~~swift\nprint(1)\n~~~" : name + " " + question
                try emit(["event": "answer", "text": reply, "thread": name == "review" ? "existing" : "created"])
            }
        case "record":
            let automatic = input["autoFinish"] as? Bool == true
            let followUp = input["afterPlayback"] as? Bool == true
            precondition(input["afterPlayback"] == nil || (automatic && followUp))
            try emit(["event": "recording"])
            // Two empty pauses in one request. Only the final take returns a draft.
            if automatic {
                for _ in 0..<2 {
                    try emit(["event": "transcribing"])
                    try emit(["event": "recording"])
                }
            }
            let forced = ProcessInfo.processInfo.environment["FLOW_TEST_TRANSCRIPT"]
            if !automatic || forced != nil {
                guard let line = readLine(), line.contains("finish") else { return }
            }
            try emit(["event": "transcribing"])
            let words = automatic && !followUp ? "opening words" : "recorded words"
            try emit(["event": "transcript", "text": forced ?? words])
        case "controller":
            precondition((input["controller"] as! String).hasSuffix("/Contents/MacOS/flow-control"))
            try emit(["event": "ready", "identity": "verified"])
        default:
            preconditionFailure("unexpected request")
        }
    }

    @MainActor
    static func wait(file: StaticString = #fileID, line: UInt = #line, _ predicate: () -> Bool) async throws {
        for _ in 0..<500 {
            if predicate() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        preconditionFailure("timed out waiting for desktop state", file: file, line: line)
    }

    @MainActor static func providerSettings(_ executable: URL) async throws {
        let store = AIProviderStore(executable: executable)
        precondition(store.currentLabel() == "Checking…" && store.busy)
        try await wait { !store.busy }
        let initial = store.catalog!
        let codex = initial.choices[0]
        let kiro = initial.choices[1]
        precondition(store.currentLabel() == "Codex · profile · high")
        precondition(codex.model == "" && codex.effort == "" && kiro.summary == "Kiro CLI · CLI default")
        precondition(!codex.validModelID("--flag") && !codex.validModelID("a/../b"))
        precondition(!codex.validModelID("a b") && !codex.validModelID(String(repeating: "x", count: 121)))
        store.configure(codex, model: "small", effort: "invalid")
        precondition(!store.busy)
        store.refresh(kiro)
        try await wait { !store.busy }
        precondition(store.catalog == initial && store.error != nil && store.feedback == nil)
        store.refresh(codex)
        try await wait { !store.busy }
        precondition(store.feedback?.contains("1 model") == true && store.error == nil)
        let before = store.revision
        store.configure(kiro, model: "custom-model", effort: "")
        try await wait { !store.busy }
        precondition(store.revision > before && store.catalog?.selected == codex)
        precondition(store.catalog?.choices[1].model == "custom-model")
        store.configure(codex, model: "small", effort: "low")
        try await wait { !store.busy }
        precondition(store.currentLabel() == "Codex · Small · low")
        store.configure(codex, model: "", effort: "")
        precondition(!store.busy && store.currentLabel() == "Codex · Small · low")
        store.configure(store.catalog!.selected!, model: "no-reasoning", effort: "low")
        try await wait { !store.busy }
        precondition(store.error == nil && store.currentLabel() == "Codex · no-reasoning")
        precondition(store.feedback?.contains("CLI default") == true)
        store.configure(store.catalog!.selected!, model: "", effort: "")
        try await wait { !store.busy }
        precondition(store.currentLabel() == "Codex · profile · high")
        store.configure(codex, model: "lost-reply", effort: "")
        try await wait { !store.busy }
        precondition(store.catalog == nil && store.error != nil)
        print("Provider selection, model updates, refresh feedback and failed replies checked.")
    }

    @MainActor private static func afterNoise(_ chat: VoiceModel, start: () -> Void, stop: () -> Void) async throws {
        let key = "FLOW_TEST_TRANSCRIPT"
        let previous = ProcessInfo.processInfo.environment[key]
        setenv(key, " \n ", 1)
        defer {
            if let previous { setenv(key, previous, 1) } else { unsetenv(key) }
        }
        var starts = [Date]()
        let observer = chat.$phase.sink { if $0 == .recording { starts.append(chat.started) } }
        defer { observer.cancel() }
        start()
        try await wait { starts.count == 3 && chat.phase == .recording }
        precondition(Set(starts).count == 1, "Noise reset the listening timer")
        precondition(chat.voiceChat && !chat.needsVoiceRetry && chat.draft.isEmpty)
        stop()
        try await wait { chat.idle }
    }

    @MainActor private static func streaming(_ executable: URL, root: URL, defaults: UserDefaults) async throws {
        let output = FakeAskSpeechOutput()
        let chat = VoiceModel(executable: executable, defaults: defaults, speaker: AskSpeaker(output: output),
                              appIsActive: { true })
        defer { chat.shutdown() }
        chat.launch()
        chat.selectProject(root)
        try await wait { chat.ready && !chat.providers.busy && chat.askProvider != nil }
        chat.openChat("review")
        try await wait { chat.idle }
        precondition(!chat.streamReplies)
        chat.setReadAnswers(true)
        let answer = "Your answer is ready. Read this next."
        chat.draft = "stream disabled"
        chat.submit()
        try await wait { chat.idle && chat.speakingID != nil }
        precondition(output.utterances.count == 1 && output.utterances.last?.speechString == answer)
        output.finish(true)
        chat.setStreamReplies(true)
        precondition(defaults.bool(forKey: "ask.streamReplies"))

        func begin(_ question: String) async throws {
            let count = chat.turns.count
            chat.draft = question
            chat.submit()
            try await wait { chat.speakingID != nil }
            precondition(chat.phase == .asking && chat.turns.count == count && chat.draft == question)
            precondition(output.utterances.last?.speechString == "Your answer is ready.")
        }

        try await begin("stream stop")
        chat.endVoiceChat()
        let stopped = output.utterances.count
        try Data().write(to: root.appending(path: "stream stop"))
        try await wait { chat.idle }
        precondition(chat.turns.last?.answer == answer && chat.speakingID == nil && output.utterances.count == stopped)

        try await begin("stream cancel")
        chat.cancel()
        precondition(chat.idle && chat.speakingID == nil && chat.draft == "stream cancel")
        try await begin("stream failure")
        try Data().write(to: root.appending(path: "stream failure"))
        try await wait { chat.idle }
        precondition(chat.speakingID == nil && !chat.error.isEmpty && chat.draft == "stream failure")

        chat.setReadAnswers(false)
        chat.draft = "stream follow-up"
        chat.startVoiceChat()
        try await begin("stream follow-up")
        let id = chat.speakingID
        output.finish(true)
        precondition(chat.phase == .asking && chat.voiceChat && chat.speakingID == id)
        try Data().write(to: root.appending(path: "stream follow-up"))
        try await wait { chat.idle && chat.turns.last?.id == id }
        precondition(chat.speakingID == id && output.utterances.last?.speechString == "Read this next.")
        output.finish(true)
        try await wait { chat.idle && chat.draft == "recorded words" }
        precondition(chat.speakingID == nil && chat.voiceChat)
        print("Streaming Ask gated provisional speech, cancellation, failure and microphone follow-up.")
    }

    @MainActor private static func conversation(_ executable: URL, root: URL, defaults: UserDefaults) async throws {
        let output = FakeAskSpeechOutput()
        var active = true
        let chat = VoiceModel(executable: executable, defaults: defaults, speaker: AskSpeaker(output: output),
                              appIsActive: { active })
        defer { chat.shutdown() }
        chat.launch()
        chat.selectProject(root)
        try await wait { chat.ready && !chat.providers.busy && chat.askProvider != nil }
        precondition(!chat.readAnswers && !chat.voiceChat)
        chat.openChat("review")
        try await wait { chat.idle }
        precondition(output.utterances.isEmpty && chat.turns.count == 2)
        chat.draft = "explain **this**"
        chat.startVoiceChat()
        precondition(chat.voiceChat && chat.idle && chat.turns.count == 2)
        chat.submit()
        // A transient switch during CLI work should not disarm the next reply.
        active = false
        chat.resignActive()
        active = true
        try await wait { chat.speakingID != nil }
        precondition(chat.turns.count == 3 && chat.speakingID == chat.turns.last?.id)
        precondition(chat.deletion(for: "review") == nil)
        precondition(output.utterances.last?.speechString.contains("**") == false)
        output.finish(true)
        try await wait { chat.idle && chat.draft == "recorded words" }
        precondition(chat.voiceChat && chat.turns.count == 3 && chat.conversation == "review")
        precondition(chat.deletion(for: "review") != nil)
        chat.submit()
        try await wait { chat.speakingID != nil }
        precondition(chat.turns.count == 4 && chat.turns.last?.question == "recorded words")
        chat.endVoiceChat()
        output.finish(true)
        precondition(chat.speakingID == nil && chat.idle && !chat.voiceChat)
        // A focus change can happen before a long CLI answer or during playback.
        chat.setReadAnswers(true)
        chat.draft = "background"
        chat.startVoiceChat()
        chat.submit()
        active = false
        chat.resignActive()
        try await wait { chat.idle }
        precondition(!chat.voiceChat && chat.speakingID == nil && chat.error.contains("Start voice chat"))
        chat.startVoiceChat()
        precondition(chat.idle && !chat.voiceChat)
        active = true
        chat.setReadAnswers(false)
        chat.startVoiceChat()
        precondition(chat.phase == .starting)
        chat.resignActive()
        precondition(chat.idle && !chat.voiceChat && chat.error.contains("Start voice chat"))
        try await afterNoise(chat, start: chat.startVoiceChat, stop: chat.resignActive)
        precondition(!chat.voiceChat && !chat.needsVoiceRetry && chat.error.contains("Start voice chat"))
        try await afterNoise(chat, start: chat.startVoiceChat, stop: chat.finish)
        precondition(chat.voiceChat && chat.needsVoiceRetry && chat.draft.isEmpty)
        chat.record()
        try await wait { chat.idle && chat.draft == "opening words" }
        precondition(chat.error.isEmpty && chat.voiceChat && !chat.needsVoiceRetry)
        chat.submit()
        try await wait { chat.speakingID != nil }
        chat.resignActive()
        output.finish(true)
        precondition(chat.idle && !chat.voiceChat && chat.draft.isEmpty && chat.error.contains("Start voice chat"))
        chat.draft = "late focus notification"
        chat.startVoiceChat()
        chat.submit()
        try await wait { chat.speakingID != nil }
        active = false
        output.finish(true)
        precondition(chat.idle && !chat.voiceChat && chat.draft.isEmpty && chat.error.contains("Start voice chat"))
        active = true
        chat.draft = "code only"
        chat.startVoiceChat()
        precondition(chat.error.isEmpty)
        chat.submit()
        try await wait { chat.speakingID != nil }
        precondition(output.utterances.last?.speechString == "The code is on screen.")
        output.finish(true)
        try await wait { chat.idle && chat.draft == "recorded words" }
        precondition(chat.voiceChat)
        chat.draft = ""
        chat.read(chat.turns.last!)
        precondition(chat.voiceChat && chat.speakingID != nil && chat.playbackRequest("Stop reading"))
        precondition(chat.speakingID == nil && !chat.voiceChat)
        // Editing while a reply plays must keep the mic closed.
        chat.draft = "follow up"
        chat.startVoiceChat()
        chat.submit()
        try await wait { chat.speakingID != nil }
        chat.draft = "typed instead"
        output.finish(true)
        precondition(chat.idle && !chat.voiceChat && chat.draft == "typed instead")
        chat.setReadAnswers(true)
        chat.draft = "read aloud"
        chat.submit()
        active = false
        chat.resignActive()
        try await wait { chat.idle }
        precondition(chat.speakingID != nil)
        active = true
        output.finish(true)
        precondition(chat.idle && chat.draft.isEmpty && !chat.voiceChat)
        chat.read(chat.turns[0])
        chat.resignActive()
        precondition(chat.speakingID == chat.turns[0].id)
        output.finish(false)
        precondition(chat.speakingID == nil && !chat.error.isEmpty)
        chat.error = ""
        chat.read(chat.turns[0])
        chat.openChat(nil)
        precondition(chat.error.isEmpty)
        output.finish(true)
        precondition(chat.idle && chat.speakingID == nil && chat.turns.isEmpty)
        chat.startVoiceChat()
        precondition(!chat.idle)
        try await wait { chat.idle && chat.draft == "opening words" }
        chat.submit()
        chat.leaveAsk()
        try await wait { chat.idle }
        precondition(chat.speakingID == nil && !chat.voiceChat && chat.turns.count == 1)
        chat.showAsk()
        chat.setReadAnswers(false)
        chat.openChat(nil)
        let choices = chat.providers.catalog!.choices
        chat.providers.select(choices[1])
        try await wait { !chat.providers.busy }
        chat.draft = "saved"
        chat.startVoiceChat()
        precondition(!chat.voiceChat && !chat.continuingChat)
        chat.setSaveLocally(true)
        chat.submit()
        try await wait { chat.idle }
        let name = chat.conversation!
        precondition(chat.localConversation && chat.annotationDestination == nil)
        precondition(chat.providerLabel(for: name) == "Kiro CLI" && chat.turns.count == 1)
        let beforeReply = chat.deletion(for: name)!
        chat.draft = "follow up"
        chat.providers.select(choices[0])
        try await wait { !chat.providers.busy }
        precondition(chat.needsProviderSwitch && !chat.canSendQuestion && chat.askProvider == choices[1])
        chat.providers.select(choices[1])
        try await wait { !chat.providers.busy }
        chat.submit()
        try await wait { chat.idle }
        precondition(chat.conversation == name && chat.turns.count == 2)
        chat.draft = "keep this draft"
        chat.deleteChat(beforeReply)
        precondition(!chat.loading && !chat.error.isEmpty && chat.names.contains(name))
        let codex = chat.deletion(for: "review")!
        precondition(!codex.local)
        chat.deleteChat(codex)
        try await wait { !chat.loading }
        precondition(!chat.names.contains("review") && chat.deletion(for: "review") == nil)
        precondition(chat.conversation == name && chat.turns.count == 2 && chat.draft == "keep this draft")
        precondition(chat.error.isEmpty)
        let local = chat.deletion(for: name)!
        precondition(local.local)
        chat.startVoiceChat()
        precondition(chat.voiceChat)
        chat.deleteChat(local)
        try await wait { !chat.loading }
        precondition(chat.turns.isEmpty && !chat.names.contains(name) && !chat.saveLocally && !chat.voiceChat)
        print("Ask playback, reviewed follow-ups, context and cancellation passed.")
    }

    @MainActor private static func interview(_ executable: URL, root: URL, defaults: UserDefaults) async throws {
        let incomplete = #"{"question":"Who?","recommendation":"Staff.","choices":["Staff","Guests"]}"#
        let card = GrillCard.parse("```json\n" + incomplete + "\n```")
        precondition(card?.spoken == "Who?\n\nStaff." && card?.why.isEmpty == true)
        let invalid = Turn(question: "Idea", answer: "{bad", provider: "Test", grill: GrillStep(action: .start))
        precondition(invalid.unreadableCard && !invalid.answer.contains("{bad"))
        let regular = Turn(question: "Example", answer: incomplete, provider: "Test")
        precondition(regular.grillCard == nil && regular.answer == incomplete)
        let output = FakeAskSpeechOutput()
        let chat = VoiceModel(executable: executable, defaults: defaults, speaker: AskSpeaker(output: output),
                              appIsActive: { true })
        defer { chat.shutdown() }
        chat.launch()
        chat.selectProject(root)
        try await wait { chat.ready && !chat.providers.busy && chat.askProvider != nil }
        chat.openChat("review")
        try await wait { chat.idle }
        chat.toggleGrill()
        precondition(!chat.grillLab && !chat.grilling)
        chat.setGrillLab(true)
        chat.toggleGrill()
        chat.draft = "Plan access"
        chat.startVoiceChat()
        chat.submit()
        try await wait { chat.speakingID != nil }
        let spoken = output.utterances.last!.speechString.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        precondition(spoken == "Who is this for? Start with staff.")
        precondition(chat.grillStarted && chat.grillPrompt?.choices == ["Staff", "Guests"])
        precondition(chat.grillPrompt?.why == "Only staff can sign in.")
        precondition(!chat.handsFreeLab && chat.readingLine == 1)
        chat.toggleReading()
        precondition(chat.paused && chat.playbackRequest("Continue"))
        precondition(!chat.paused && !chat.playbackRequest("Read from line two."))
        precondition(!chat.playbackRequest("Correct lines 1 to 2"))
        precondition(!chat.grillClarifying && chat.grillDecisions.isEmpty && chat.draft.isEmpty)
        precondition(chat.turns.count == 3 && chat.voiceChat && !chat.paused)
        output.finish(true)
        try await wait { chat.idle && chat.draft == "recorded words" }
        precondition(chat.voiceChat && chat.grillDecisions.isEmpty && chat.turns.count == 3)
        chat.submit()
        try await wait { chat.speakingID != nil }
        try await afterNoise(chat, start: { output.finish(true) }, stop: chat.finish)
        precondition(chat.voiceChat && chat.needsVoiceRetry && chat.draft.isEmpty)
        chat.submit()
        precondition(chat.idle && chat.turns.count == 4)
        chat.record()
        try await wait { chat.idle && chat.draft == "recorded words" }
        precondition(chat.voiceChat && !chat.needsVoiceRetry && chat.grillPrompt?.question == "How should they sign in?")
        chat.endVoiceChat()
        precondition(chat.grillDecisions.first?.answer == "recorded words")
        chat.draft = ""
        chat.grillChoose("Invite")
        precondition(chat.idle && chat.draft == "Invite" && chat.turns.count == 4)
        chat.submit()
        try await wait { chat.idle }
        chat.grillRevisit(0)
        precondition(chat.grillRevision == 0 && chat.draft == "recorded words")
        chat.cancelGrillEdit()
        precondition(chat.grillRevision == nil && chat.grillDecisions.count == 2)
        chat.grillRevisit(0)
        chat.draft = "Guests"
        precondition(chat.grillDecisions.count == 2)
        chat.submit()
        try await wait { chat.idle }
        precondition(chat.grillDecisions.map(\.answer) == ["Guests"])
        chat.grillWrapUp()
        precondition(chat.grillWrapping && chat.draft == "Wrap up" && chat.idle)
        chat.startVoiceChat()
        chat.submit()
        try await wait { chat.speakingID != nil }
        precondition(chat.turns.last?.isGrillPlan == true && chat.turns.last?.answer.contains("Invite guests.") == true)
        output.finish(true)
        precondition(!chat.voiceChat && !chat.grilling && chat.idle && chat.draft.isEmpty)

        chat.selectProject(root.appending(path: "interview"))
        try await wait { !chat.loading }
        chat.openChat("review")
        try await wait { chat.idle }
        precondition(chat.grilling && chat.grillStarted && chat.grillDecisions.map(\.answer) == ["Staff"])
        precondition(chat.grillPrompt?.question == "How should they sign in?" && chat.speakingID == nil)
        chat.toggleGrill()
        chat.draft = "Regular question"
        chat.openChat(nil)
        chat.openChat("review")
        try await wait { chat.idle }
        precondition(!chat.grilling && chat.draft == "Regular question")
        chat.draft = ""
        chat.toggleGrill()
        chat.grillRevisit(0)
        chat.draft = "Guests"
        chat.openChat(nil)
        chat.openChat("review")
        try await wait { chat.idle }
        precondition(chat.grilling && chat.grillRevision == 0 && chat.draft == "Guests")
        chat.submit()
        try await wait { chat.idle }
        precondition(chat.grillDecisions.map(\.answer) == ["Guests"])
        chat.setGrillLab(false)
        precondition(!chat.grilling && chat.turns.count == 3)
        let saved = chat.turns.first!
        precondition(saved.passages(grillLab: false) == AskMarkdown.passages(saved.answer))
        chat.read(saved)
        precondition(chat.speakingID == saved.id && chat.readingLine == 1)
        chat.endVoiceChat()
        chat.openChat(nil)
        chat.providers.select(chat.providers.catalog!.choices[1])
        try await wait { !chat.providers.busy }
        chat.setGrillLab(true)
        chat.toggleGrill()
        precondition(!chat.grilling && !chat.saveLocally)
        chat.setSaveLocally(true)
        chat.toggleGrill()
        chat.draft = "Plan access"
        chat.submit()
        try await wait { chat.idle }
        precondition(chat.grillStarted && chat.localConversation && chat.askProvider?.id == "kiro-cli")
        print("Grill me checked voice review, choices, revision, wrap-up, history and local opt-in.")
    }

    @MainActor static func main() async throws {
        if CommandLine.arguments.dropFirst().first == "desktop" { try fixture(); return }
        AskSpeakerTests.run()
        runClarifyTests()
        runVoiceReplyTests()
        let domain = "app.aihq.flow.test." + UUID().uuidString
        let prefs = UserDefaults(suiteName: domain)!
        defer { prefs.removePersistentDomain(forName: domain) }
        let executable = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
        try await providerSettings(executable)
        // This helper waits on a private pipe and never opens or lists real windows.
        let targets = Targets(practiceExecutable: URL(fileURLWithPath: "/bin/cat"), runningApps: { [] })
        let model = VoiceModel(executable: executable, defaults: prefs, targets: targets)
        defer { model.shutdown() }
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        try await streaming(executable, root: root, defaults: prefs)
        prefs.removePersistentDomain(forName: domain)
        try await conversation(executable, root: root, defaults: prefs)
        prefs.removePersistentDomain(forName: domain)
        try await runHandsFreeTests(executable, root: root, defaults: prefs)
        prefs.removePersistentDomain(forName: domain)
        try await interview(executable, root: root, defaults: prefs)
        prefs.removePersistentDomain(forName: domain)
        model.launch()
        model.record()
        precondition(model.idle && !model.ready)
        model.selectProject(root)
        try await wait { !model.loading && !model.checking && !model.providers.busy }
        let choices = model.providers.catalog!.choices
        let codex = choices[0]
        precondition(model.defaultProvider == codex && model.options.provider == "codex")
        let noSelection = AIProviderStore.Catalog(DesktopEvent(event: .providers, selected: "", providers: choices))
        precondition(noSelection?.selected == nil && noSelection?.choices == choices)
        model.providers.select(choices[2])
        precondition(!model.providers.busy && model.defaultProvider == codex)
        model.providers.select(choices[3])
        try await wait { !model.providers.busy }
        model.options.planner = .cli
        precondition(!model.canSendQuestion && !model.options.validProvider)
        model.providers.select(choices[1])
        try await wait { !model.providers.busy }
        model.options.vision = true
        precondition(model.options.provider == "kiro-cli" && !model.options.requestsPlannerImage)
        precondition(model.options.validProvider && model.options.reviewLabel == "Kiro CLI")
        model.options.planner = .offline
        model.draft = "keep waiting"
        let sent = Date()
        model.submit()
        precondition(model.started >= sent && model.askStatus == "Preparing question for Kiro CLI…")
        try await wait { model.askStatus == "Kiro CLI is using a tool…" }
        precondition(model.phase == .asking && model.error.isEmpty && model.turns.isEmpty)
        precondition(model.askActivity == nil)
        precondition(model.elapsed(at: model.started.addingTimeInterval(65.9)) == "01:05")
        model.cancel()
        precondition(model.idle && model.error.isEmpty && model.draft == "keep waiting" && !model.canRetryQuestion)
        model.draft = "active"
        model.submit()
        try await wait { model.askStatus == "Kiro CLI is working with an agent…" }
        precondition(model.askActivity?.total == 7)
        precondition(model.askActivity?.breakdown == "2 commands · 1 read · 2 searches · 1 agent call · 1 tool call")
        model.providers.select(codex)
        try await wait { !model.providers.busy }
        precondition(model.askStatus == "Kiro CLI is working with an agent…" && model.askActivity?.total == 7)
        model.cancel()
        precondition(model.askStatus == nil && model.askActivity == nil && model.draft == "active")
        model.providers.select(choices[1])
        try await wait { !model.providers.busy }
        model.draft = "timeout"
        model.submit()
        try await wait { model.idle }
        precondition(model.canRetryQuestion && model.error.contains("Kiro CLI timed out"))
        precondition(model.askStatus == nil && model.askActivity == nil)
        model.retryQuestion()
        precondition(model.phase == .asking && model.askStatus == "Preparing question for Kiro CLI…")
        precondition(model.askActivity == nil)
        try await wait { model.idle }
        precondition(model.canRetryQuestion && model.draft == "timeout")
        model.providers.select(codex)
        try await wait { !model.providers.busy }
        model.retryQuestion()
        precondition(model.idle && !model.canRetryQuestion && model.draft == "timeout")
        model.providers.select(choices[1])
        try await wait { !model.providers.busy }
        model.draft = "independent"
        model.submit()
        try await wait { model.idle }
        precondition(model.conversation == nil && model.draft.isEmpty && model.turns.count == 1)
        precondition(model.turns[0].provider == "Kiro CLI" && model.turns[0].answer == "one-off independent")
        precondition(model.askStatus == nil && model.askActivity == nil)
        precondition(model.turns[0].activity?.actionCount == "8 actions" && model.turns[0].elapsed != nil)
        print("One-off Ask and text-only planning followed the selected provider.")

        precondition(model.hexVersion == "test" && model.names == ["review"])
        model.openChat("review")
        precondition(model.phase == .restoring)
        model.record()
        try await wait { model.idle }
        precondition(model.turns.map(\.question) == ["first", "second"])
        precondition(model.turns.map(\.answer) == ["one", "two"])
        precondition(model.turns.allSatisfy { $0.activity == nil && $0.elapsed == nil })
        let image = Data(base64Encoded: png)!
        precondition(!model.reviewAnnotation(Data(), words: "bad input"))
        precondition(!model.reviewAnnotation(image + Data(repeating: 0, count: 1_048_577), words: ""))
        precondition(!model.reviewAnnotation(image, words: String(repeating: "x", count: 65_537)))
        model.draft = "existing draft"
        precondition(model.reviewAnnotation(image, words: "marked area"))
        precondition(!model.reviewAnnotation(image, words: "replacement"))
        let selected = model.annotationDestination!
        model.submit()
        precondition(model.idle && model.draft == "existing draft" && model.annotation == nil)
        model.openChat(nil)
        model.attachAnnotation(to: selected)
        precondition(model.annotation == nil && model.pendingAnnotation != nil && model.draft.isEmpty)
        model.openChat("review")
        try await wait { model.idle }
        model.attachAnnotation(to: selected)
        precondition(model.annotation == image && model.pendingAnnotation == nil)
        precondition(model.draft == "existing draft\nmarked area")
        model.openChat(nil)
        precondition(model.annotation == nil && model.draft.isEmpty)
        model.openChat("review")
        try await wait { model.idle }
        precondition(model.annotation == image)
        precondition(model.askProvider == codex && model.defaultProvider == choices[1])
        let offline = root.appending(path: "offline")
        try Data().write(to: offline)
        model.submit()
        try await wait { model.idle }
        precondition(model.canRetryQuestion && model.error.contains("Codex timed out due to inactivity"))
        precondition(model.annotation == image && model.draft == "existing draft\nmarked area" && model.turns.count == 2)
        try FileManager.default.removeItem(at: offline)
        model.retryQuestion()
        precondition(model.phase == .asking && !model.canRetryQuestion && model.error.isEmpty)
        try await wait { model.idle }
        precondition(model.annotation == nil && model.draft.isEmpty && model.turns.count == 3)
        precondition(model.turns.last?.provider == "Codex")
        precondition(model.turns.last?.activity?.actionCount == "1 action")
        model.providers.select(codex)
        try await wait { !model.providers.busy }
        precondition(model.defaultProvider == codex)
        model.openChat("review")
        try await wait { model.idle }
        precondition(model.reviewAnnotation(image, words: "discard me"))
        model.discardAnnotation()
        precondition(model.pendingAnnotation == nil && model.draft.isEmpty)
        precondition(model.reviewAnnotation(image, words: ""))
        model.selectProject(root.appending(path: "other"))
        try await wait { !model.loading }
        model.openChat("review")
        try await wait { model.idle }
        model.attachAnnotation(to: selected)
        precondition(model.annotation == nil && model.pendingAnnotation != nil)
        model.attachAnnotation(to: model.annotationDestination!)
        precondition(model.annotation == image)
        model.removeImage()
        precondition(model.annotation == nil)
        model.selectProject(root)
        try await wait { !model.loading }
        model.openChat("review")
        try await wait { model.idle }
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
        precondition(model.turns[2].activity == nil && model.turns[2].elapsed != nil)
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
        precondition(model.canRetryQuestion)
        model.draft = "edited"
        model.retryQuestion()
        precondition(!model.canRetryQuestion && model.idle && model.draft == "edited")
        model.draft = "fail"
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
        let otherProject = next.deletion(for: "review")!
        next.selectProject(root.appending(path: "mismatch"))
        try await wait { !next.loading }
        next.openChat("review")
        try await wait { next.idle }
        next.draft = "unsent"
        next.deleteChat(otherProject)
        precondition(!next.loading && !next.error.isEmpty && next.names.contains("review"))
        next.deleteChat(next.deletion(for: "review")!)
        try await wait { !next.loading }
        precondition(!next.error.isEmpty && next.conversation == "review" && next.draft == "unsent")
        precondition(next.turns.count == 2 && next.names.contains("review"))
        next.selectProject(root.appending(path: "changed"))
        try await wait { !next.loading }
        next.openChat("review")
        try await wait { next.idle }
        precondition(next.historyUnavailable && !next.ready && next.turns.isEmpty)
        next.deleteChat(next.deletion(for: "review")!)
        try await wait { !next.loading }
        precondition(next.ready && next.names.isEmpty && next.conversation == nil && next.error.isEmpty)
        print("Ask deletion checked stale confirmations, mismatched replies and unavailable Codex history.")
        next.shutdown()

        model.selectMode(.computer)
        try await wait { !model.connecting }
        model.practice()
        precondition(model.ready && model.target?.isPractice == true)
        model.options = TaskOptions(cli: codex, vision: true)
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
        model.options = TaskOptions(ai: ComputerAI(planner: .offline))
        model.selectComputerMode(.buttons)
        model.draft = "Click Blue, then click Green"
        model.submit()
        try await wait { model.task?.stage == .approval }
        let buttons = model.task!
        precondition(buttons.options.buttons && buttons.plan?.review?.rows.count == 2)
        buttons.respond(.approve, prompt: buttons.promptID)
        try await wait { buttons.stage == .finished }
        precondition(buttons.receipts.map(\.outcome) == ["verified", "verified"])
        model.dismissTask()
        model.selectComputerMode(.tasks)
        model.listControls()
        try await wait { model.showControls }
        model.draftControl(WindowControl(ref: "c1", name: "Red then click Green", role: "button"))
        precondition(model.draft.isEmpty && !model.showControls)
        model.listControls()
        try await wait { model.showControls }
        precondition(model.controls[0].bounds?.x == -100 && model.controls[1].bounds == nil)
        model.draftControl(model.controls[0])
        precondition(model.draft == "Click Blue" && model.task == nil)
        for cancel in [false, true] {
            if cancel {
                model.options = TaskOptions(ai: ComputerAI(planner: .local, localModel: "1234/test"), vision: true, allowSwitch: true)
                model.draft = "local test"
            }
            model.submit()
            let task = model.task!
            precondition(task.stage == .working)
            task.start()
            try await wait { task.status == "Planning" }
            if !cancel {
                model.stopWatch(background)
                precondition(model.watches[0].state == .stopped && task.stage == .working)
                model.removeWatch(background)
                precondition(model.watches.isEmpty)
            }
            task.respond(.pause)
            try await wait { task.readyForCorrection }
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
        model.options = TaskOptions(ai: ComputerAI(planner: .offline))
        model.draft = "late result"
        model.submit()
        let late = model.task!
        try await wait { late.stage == .approval }
        late.respond(.approve, prompt: late.promptID)
        try await wait { late.status == "Verifying" }
        late.stop()
        try await wait { late.stage == .failed }
        precondition(late.status.contains("may have finished before Stop"))
        model.dismissTask()
        precondition(!ComputerAI(planner: .local, localModel: "0/test").valid)
        model.draft = "invalid batch"
        model.submit()
        try await wait { model.task?.stage == .failed }
        precondition(model.task!.status.contains("Unexpected"))
        model.dismissTask()
        model.watchText = "changes"
        model.startWatch()
        try await wait { model.watches.first?.status == "Monitoring" }
        model.draft = "Click Blue"
        targets.stopPractice()
        model.submit()
        precondition(model.idle && model.task == nil && !model.error.isEmpty)
        model.shutdown()
        precondition(model.watches.isEmpty)
        print("Voice model tests passed")
    }
}
