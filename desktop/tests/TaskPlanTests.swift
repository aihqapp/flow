import Darwin
import Foundation

// Executed as a model harness and a private JSONL peer. The only target
// is a pipe-backed /bin/cat. No live keyboard, screen, or microphone.
@main
enum TaskPlanTests: PlanFixture {
    static let spokenGoal = "Click Blue, then click Green"
    static let lostPeer = ["forced exit", "broken json", "missing receipts"]

    static func peer() throws {
        let input = try request()
        let op = input["op"] as! String
        if op == "browsersession" {
            precondition(input.keys.sorted() == ["op"])
            precondition(CommandLine.arguments.count == 2)
            try emit(["event": "question", "text": "Browser session", "token": "tab"])
            let reply = try request("answer")
            precondition(reply["text"] as? String == "Finish")
            precondition(reply["token"] as? String == "tab")
            return try emit(["event": "result", "text": "Temporary browser closed"])
        }
        if op == "controller" {
            if getenv("FLOW_FIXTURE_CONTROLLER_DENIED") != nil {
                return try emit(["event": "error", "text": "The controller needs macOS Accessibility access."])
            }
            return try emit(["event": "ready", "identity": "sample"])
        }
        if op == "providers" {
            let cli: Object = ["id":"codex", "label":"Fixture", "installed":true,
                               "ask":true, "rewrite":true, "planner":true]
            return try emit(["event":"providers", "selected":"codex", "providers":[cli]])
        }
        if op == "byok" {
            precondition(CommandLine.arguments.count == 2 && input["host"] as? String == "provider.example")
            let action = input["action"] as? String
            precondition(input["key"] as? String == (action == "save" ? "fixture-credential" : nil))
            return try emit(["event": "byok", "keyPresent": action == "save"])
        }
        if op == "record" {
            // Computer Use requests silence detection even if the user
            // chooses to finish this particular recording manually.
            precondition(input["autoFinish"] as? Bool == true)
            try emit(["event": "recording"])
            _ = try request("finish")
            try emit(["event": "transcribing"])
            return try emit(["event": "transcript", "text": spokenGoal])
        }
        if op == "listen" {
            try emit(["event": "recording"])
            try emit(["event": "progress", "token": "speech"])
            _ = try request("finish")
            try emit(["event": "transcribing"])
            try emit(["event": "progress", "text": "approve"])
            try emit(["event": "recording"])
            _ = try request("finish")
            return try emit(["event": "result", "token": "stopTask"])
        }
        let text = input["text"] as! String
        precondition(input["key"] == nil)
        precondition(input["protocol"] as? Int == 2)
        if op == "applications" {
            precondition(input["conversation"] as? Bool == true)
            if text == "Open Fixture" {
                var offer = prompt(1, "action")
                offer["total"] = 1
                offer["rows"] = [["ordinal": 1, "operation": "open_app", "target": "Fixture",
                                  "classification": "routine", "routine_eligible": true,
                                  "values": "", "effect": "Open", "proof": "Activated"]]
                try emit(offer)
                try decision(1, "routine")
                return try emit(["event": "result", "text": "Opened", "outcome": "verified", "total": 1,
                                 "session": "run", "revision": 1, "application_pid": -1,
                                 "application_started": 1, "application_path": "/fixture",
                                 "receipts": [["ordinal": 1, "outcome": "verified"]]])
            }
            precondition(input["review_mode"] as? String == "action" && text == "Open Sample")
            precondition(input["provider"] == nil && input["pid"] == nil && input["window_id"] == nil)
            return try emit(["event": "error", "text": "No matching app in this fixture."])
        }
        if text == "ineligible turn" {
            try emit(prompt(1, "action"))
            return
        }
        if text == "authorized inspection" {
            precondition(input["conversation"] as? Bool == true && input["review_mode"] as? String == "action")
            var share = prompt(1, "share")
            share["planner_image"] = false
            try emit(share)
            try decision(1, "authorized_text")
            let receipt: Object = ["ordinal": 1, "outcome": "verified"]
            try emit(["event": "progress", "session": "run", "revision": 1, "total": 1, "receipts": [receipt]])
            return try emit(["event": "result", "text": "Checked", "outcome": "verified", "total": 1,
                             "switch_state": "off", "session": "run", "revision": 1, "receipts": [receipt]])
        }
        if ["verified math", "second math", "Type 357", "routine turn", "risk turn", "interrupt turn", "pause race", "replace scope"].contains(text) {
            precondition(input["conversation"] as? Bool == true)
            precondition(input["review_mode"] as? String == "action")
            var receipts = [Object]()
            var revision = 1
            if text == "interrupt turn" || text == "pause race" || text == "replace scope" {
                // Routine work never presents a decision in this surface.
                // Pause a pending critical effect before sending any input.
                try emit(prompt(1, "sensitive"))
                interrupted()
                _ = try request("pause")
                try emit(["event": "progress", "session": "run", "revision": 1, "paused": true,
                          "total": 2, "receipts": receipts, "text": "Interrupted"])
                if text == "replace scope" {
                    _ = try request("cancel")
                    return try emit(["event": "cancelled", "text": "Stopped", "session": "run", "revision": 1,
                                     "total": 2, "outcome": "cancelled", "receipts": []])
                }
                let replan = try request("replan")
                precondition(replan["text"] as? String == "different request")
                revision = 2
            }
            for j in 1...2 {
                let sensitive = text == "risk turn" && j == 2
                let number = 10 * revision + j
                var offer = prompt(number, sensitive ? "sensitive" : "action", revision: revision, current: j)
                var rows = offer["rows"] as! [Object]
                if !sensitive { rows[0]["routine_eligible"] = true }
                offer["rows"] = rows
                try emit(offer)
                if text == "pause race" {
                    interrupted()
                    let message = try request("pause")
                    precondition(message["revision"] as? Int == 2)
                    try emit(["event": "progress", "session": "run", "revision": 2, "paused": true,
                              "total": 2, "receipts": receipts, "text": "Interrupted"])
                    _ = try request("cancel")
                    return try emit(["event": "cancelled", "text": "Stopped", "session": "run", "revision": 2,
                                     "total": 2, "outcome": "cancelled", "receipts": []])
                }
                try decision(number, sensitive ? "approve" : "routine", revision: revision)
                receipts.append(["ordinal": j, "outcome": "verified"])
                try emit(["event": "progress", "session": "run", "revision": revision, "total": 2, "receipts": receipts])
            }
            let result = text == "verified math" ? "Result is 357." : text == "second math" ? "Result is 812." : "Done"
            return try emit(["event": "result", "text": result, "outcome": "verified", "total": 2,
                             "receipts": receipts, "revision": revision, "session": "run"])
        }
        if text == "busy" {
            try emit(["event": "progress", "text": "Ready"])
            // Do not drain stdin. The urgent channel must work independently.
            interrupted()
            return try emit(["event": "cancelled", "text": "Interrupted"])
        }
        if op != "start" {
            precondition(input["vision"] == nil && input["allow_switch"] == nil)
        }
        if op == "computer" {
            precondition(input["local_vision"] == nil && input["provider"] == nil)
        } else {
            precondition(input["local_vision"] as? Bool == (text == "visual"))
            if op == "start" {
                precondition(input["vision"] as? Bool == (text == "disclose" || text == "revoke"))
                precondition(input["allow_switch"] as? Bool == (text == "disclose" || lostPeer.contains(text)))
            }
        }
        switch text {
        case "rejected", "uncertain":
            try emit(prompt())
            try decision(1, "approve")
            let uncertain = text == "uncertain"
            let receipts: [Object] = uncertain ? [["ordinal": 1, "outcome": "uncertain"]] : []
            return try emit(["event": "error", "session": "run", "revision": 1, "total": 2,
                             "text": uncertain ? "Action unconfirmed" : "Rejected before input",
                             "outcome": uncertain ? "uncertain" : "blocked", "receipts": receipts])
        case "share exit":
            try emit(prompt(1, "share"))
            try decision(1, "approve")
            Darwin._exit(17)
        case "disclose", "revoke", "forced exit", "broken json", "missing receipts":
            precondition(op == "start" && input["provider"] as? String == "local:1234/fixture")
            var share = prompt(1, "share")
            share["planner_image"] = !lostPeer.contains(text)
            try emit(share)
            if text == "revoke" {
                interrupted()
                _ = try request("cancel")
                return try emit(["event": "cancelled", "session": "run", "revision": 1, "total": 0,
                                 "text": "Revoked", "outcome": "cancelled", "receipts": []])
            }
            try decision(1, "approve")
            var action = prompt(2, "sensitive")
            var rows = action["rows"] as! [Object]
            rows[0]["operation"] = "switch_app"
            rows[0]["target"] = "Atlas"
            rows[1]["operation"] = "set_state"
            rows[1]["classification"] = "sensitive"
            action["rows"] = rows
            try emit(action)
            try decision(2, "approve")
            let first: Object = ["ordinal": 1, "outcome": "verified"]
            try emit(["event": "progress", "session": "run", "revision": 1, "total": 2, "receipts": [first],
                      "undoChange": "push", "undoEntry": "fixture inverse"])
            var fresh = prompt(3, "sensitive", current: 2)
            fresh["scope"] = "Atlas window"
            fresh["rows"] = [rows[1]]
            try emit(fresh)
            try decision(3, "approve")
            if text == "forced exit" { Darwin._exit(17) }
            if text == "broken json" {
                FileHandle.standardOutput.write(Data("{bad json}\n".utf8))
                return
            }
            if text == "missing receipts" {
                return try emit(["event": "error", "session": "run", "revision": 1, "total": 2,
                                 "text": "Partial report", "outcome": "blocked"])
            }
            let receipts: [Object] = [first, ["ordinal": 2, "outcome": "verified"]]
            try emit(["event": "progress", "session": "run", "revision": 1, "total": 2,
                      "receipts": receipts, "undoChange": "invalidate"])
            return try emit(["event": "result", "session": "run", "revision": 1, "total": 2,
                             "text": "Finished", "outcome": "verified", "receipts": receipts])
        case "legacy":
            return try emit(["event": "approval", "text": "Unbound", "token": "old",
                             "actions": [["name": "activate", "details": "Blue"]]])
        case "mixed":
            var mixed = prompt()
            mixed["actions"] = [["name": "activate", "details": "Blue"]]
            return try emit(mixed)
        case "old result":
            return try emit(["event": "result", "text": "Finished"])
        case "replan":
            try emit(prompt())
            interrupted()
            let edit = try request("replan")
            precondition(edit["session"] as? String == "run" && edit["revision"] as? Int == 1 &&
                         edit["text"] as? String == "Changed instructions")
            try emit(["event": "progress", "session": "run", "revision": 2, "total": 0, "receipts": []])
            try emit(prompt(2, revision: 2))
            try decision(2, "approve", revision: 2)
        case "manual":
            precondition(input["review_mode"] as? String == "action")
            try emit(prompt(1, "action"))
            try decision(1, "approve")
            try emit(["event": "progress", "session": "run", "revision": 1, "total": 2,
                      "receipts": [["ordinal": 1, "outcome": "verified"]]])
            try emit(prompt(2, "action", current: 2))
            try decision(2, "deny")
            return try emit(["event": "cancelled", "session": "run", "revision": 1, "total": 2,
                             "text": "Denied", "outcome": "denied",
                             "receipts": [["ordinal": 1, "outcome": "verified"]]])
        case "speech":
            try emit(prompt())
            interrupted()
            let pause = try request("pause")
            precondition(pause["session"] as? String == "run" && pause["revision"] as? Int == 1)
            try emit(["event": "progress", "session": "run", "revision": 1, "paused": true, "total": 2,
                      "receipts": [], "text": "Interrupted"])
            let resume = try request("resume")
            precondition(resume["session"] as? String == "run" && resume["revision"] as? Int == 1)
            try emit(prompt(2, revision: 2))
            interrupted()
            _ = try request("cancel")
            return try emit(["event": "cancelled", "text": "Stopped", "session": "run", "revision": 2,
                             "total": 2, "outcome": "cancelled", "receipts": []])
        case "change", "edit mode", "cannot continue":
            let editing = text == "edit mode"
            try emit(prompt(1, editing ? "action" : "plan"))
            try decision(1, "approve")
            let first: [Object] = [["ordinal": 1, "outcome": "verified"]]
            try emit(["event": "progress", "session": "run", "revision": 1, "total": 2, "receipts": first])
            if editing { try emit(prompt(2, "action", current: 2)) }
            interrupted(.released)
            let pause = try request("pause")
            precondition(pause["review_mode"] == nil)
            if text == "cannot continue" {
                return try emit(["event": "cancelled", "text": "Stopped", "session": "run", "revision": 1,
                                 "total": 2, "outcome": "cancelled", "receipts": first])
            }
            try emit(["event": "progress", "session": "run", "revision": 1, "paused": true, "total": 2,
                      "receipts": first, "text": "Interrupted"])
            let resume = try request(editing ? "replan" : "resume")
            let mode = editing ? "plan" : "action"
            precondition(resume["review_mode"] as? String == mode && resume["session"] as? String == "run")
            precondition(resume["revision"] as? Int == 1 && resume["text"] as? String == (editing ? "Click Green" : nil))
            try emit(["event": "progress", "session": "run", "revision": 2, "total": 0, "receipts": first])
            try emit(prompt(3, mode, revision: 2, current: 2))
            try decision(3, "approve", revision: 2)
        case "unknown cleanup", "missing cleanup":
            try emit(prompt())
            interrupted(text == "unknown cleanup" ? .unconfirmed : .missing)
            _ = try request("pause")
            // Even if the JSONL stream claims the task is paused, Flow
            // cannot resume without an independent cleanup receipt.
            try emit(["event": "progress", "session": "run", "revision": 1, "paused": true, "total": 2,
                      "receipts": [], "text": "Interrupted"])
            _ = try request("cancel")
            return try emit(["event": "cancelled", "text": "Stopped", "session": "run", "revision": 1,
                             "total": 2, "outcome": "cancelled", "receipts": []])
        case "visual":
            try emit(prompt())
            interrupted()
            _ = try request("cancel")
            return try emit(["event": "cancelled", "text": "Revoked", "session": "run", "revision": 1,
                             "total": 2, "outcome": "cancelled", "receipts": []])
        case "share":
            try emit(prompt(1, "share"))
            try decision(1, "approve")
            try emit(prompt(2, "sensitive"))
            try decision(2, "approve")
        case "question":
            var ask = prompt(1, "question")
            ask["choices"] = ["One", "Two"]
            try emit(ask)
            let answer = try request("answer")
            precondition(answer["prompt"] as? String == "p1" && answer["text"] as? String == "2")
            try emit(prompt(2))
            try decision(2, "approve")
        default:
            precondition(text == op || (text == spokenGoal && op == "start") ||
                         ["sent", "stale", "partial"].contains(text))
            precondition(input["review_mode"] as? String == "plan")
            try emit(prompt())
            try decision(1, "approve")
        }
        let proof = text == "sent" ? "sent" : "verified"
        let prefix: [Object] = [["ordinal": 1, "outcome": proof]]
        let revision = ["replan", "change", "edit mode"].contains(text) ? 2 : 1
        try emit(["event": "progress", "session": "run", "revision": revision, "total": 2, "receipts": prefix])
        try emit(["event": "result", "text": "Finished", "outcome": proof, "session": text == "stale" ? "old" : "run",
                  "revision": revision, "total": 2,
                  "receipts": text == "partial" ? prefix : prefix + [["ordinal": 2, "outcome": proof]]])
    }

    @MainActor static func wait(_ check: () -> Bool, line: Int = #line) async throws {
        for _ in 0..<400 {
            if check() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        fatalError("Plan fixture timeout at line \(line)")
    }

    static func validatePrompts() throws {
        func decode(_ object: Object) throws -> DesktopEvent {
            try JSONDecoder().decode(DesktopEvent.self, from: JSONSerialization.data(withJSONObject: object))
        }
        for (kind, index) in [("plan", 0), ("sensitive", 0), ("action", 1)] {
            var unsafe = prompt(1, kind)
            var rows = unsafe["rows"] as! [Object]
            rows[index]["routine_eligible"] = true
            unsafe["rows"] = rows
            let event = try decode(unsafe)
            precondition(TaskReview(event, mode: kind == "plan" ? .plan : .action) == nil)
        }
        let valid = try decode(prompt())
        var plan = TaskPlan(mode: .plan)
        precondition(plan.observe(valid))
        let id = plan.review!.id
        let expiry = plan.review!.expires
        precondition(plan.consume(UUID()) == nil)
        precondition(plan.consume(id, now: expiry) == nil)
        precondition(plan.consume(id) != nil && plan.consume(id) == nil)
        precondition(!plan.observe(valid))
        for (key, bad) in ["current": 99, "expires_in_ms": 0, "scope": "", "kind": "auto",
                           "rows": [Object](), "revision": -1, "token": "", "total": 3] as Object {
            var object = prompt()
            object[key] = bad
            let invalid = try decode(object)
            var fresh = TaskPlan(mode: .plan)
            precondition(!fresh.observe(invalid))
        }
        var manual = TaskPlan(mode: .action)
        precondition(!manual.observe(valid))

        var disclosure = prompt(1, "share")
        disclosure["planner_image"] = true
        var textOnly = TaskPlan(mode: .plan, allowsSharing: true)
        let imageRequest = try decode(disclosure)
        precondition(!textOnly.observe(imageRequest), "An image request requires per-task consent")
        var consent = TaskPlan(mode: .plan, allowsSharing: true, allowsImage: true)
        precondition(consent.observe(imageRequest) && consent.review?.plannerImage == true)
        precondition(consent.consume(consent.review?.id) != nil)
        var repeated = prompt(2, "share", revision: 2)
        repeated["planner_image"] = true
        let secondImage = try decode(repeated)
        precondition(!consent.observe(secondImage))
        var browser = TaskPlan(mode: .plan, browser: true, allowsSharing: true, allowsImage: true)
        precondition(!browser.observe(imageRequest))
        var buttons = TaskPlan(mode: .plan, buttons: true, allowsSharing: true)
        let textDisclosure = try decode(prompt(1, "share"))
        precondition(!buttons.observe(textDisclosure))
        var offline = TaskPlan(mode: .plan)
        precondition(!offline.observe(textDisclosure))
        var partial = TaskPlan(mode: .plan, allowsSharing: true, allowsImage: true)
        precondition(!partial.observe(textDisclosure), "Image-enabled requests require an explicit disclosure flag")
        for kind in ["sensitive", "plan"] {
            var candidate = prompt(1, kind)
            var rows = candidate["rows"] as! [Object]
            rows[0]["operation"] = "switch_app"
            candidate["rows"] = rows
            let request = try decode(candidate)
            var disabled = TaskPlan(mode: .plan)
            precondition(!disabled.observe(request))
            var enabled = TaskPlan(mode: .plan, allowsSwitch: true)
            precondition(enabled.observe(request) == (kind == "sensitive"))
        }

        var bound = TaskPlan(mode: .plan)
        let earlyError = try decode(["event": "error", "text": "Helper unavailable"])
        precondition(bound.finish(earlyError))
        precondition(bound.observe(valid))
        precondition(bound.consume(bound.review?.id) != nil)
        let first: Object = ["ordinal": 1, "outcome": "verified"]
        let second: Object = ["ordinal": 2, "outcome": "verified"]
        let undo: Object = ["event": "progress", "session": "run", "revision": 1, "total": 2,
                            "undoChange": "push", "undoEntry": "mock native record", "receipts": [first]]
        let update = try decode(undo)
        var isolated = TaskPlan(mode: .plan, browser: true)
        precondition(!isolated.observe(update), "Browser cannot issue native undo records")
        var premature = TaskPlan(mode: .plan)
        precondition(premature.observe(valid) && !premature.observe(update) && premature.undoOrdinal == nil)
        var native = bound
        precondition(native.observe(update) && native.undoOrdinal == 1)
        precondition(!native.observe(update), "Duplicate undo records must never be applied twice")
        let truncated = try decode(["event": "error", "session": "run", "revision": 1, "total": 1,
                                    "receipts": [first], "text": "Stopped", "outcome": "blocked"])
        precondition(!native.finish(truncated), "A failure cannot shorten the approved plan")
        let cancelled = try decode(["event": "cancelled", "session": "run", "revision": 1, "total": 2,
                                    "receipts": [first], "text": "Stopped", "outcome": "cancelled"])
        precondition(native.finish(cancelled) && native.undoOrdinal == 1)
        let persisted = try decode(undo.merging(["undoChange": "stored"]) { _, v in v }
            .filter { $0.key != "undoEntry" })
        var saved = bound
        precondition(saved.observe(persisted) && saved.undoOrdinal == 1)
        var sent = bound
        let noProof = try decode(undo.merging(["receipts": [["ordinal": 1, "outcome": "sent"]]]) { _, v in v })
        precondition(!sent.observe(noProof))
        let progress = try decode(["event": "progress", "session": "run", "revision": 1, "total": 2, "receipts": [first]])
        precondition(bound.observe(progress) && bound.receipts.count == 1)
        let result: Object = ["event": "result", "session": "run", "revision": 1, "total": 2,
                              "text": "Done", "outcome": "verified", "receipts": [first, second]]
        let invalidResults: [Object] = [
            ["session": "old"], ["revision": 0], ["revision": 2], ["total": 1], ["total": 3],
            ["receipts": [first]], ["receipts": [first, first]], ["receipts": [second, first]],
            ["receipts": [["ordinal": 1, "outcome": "satisfied"], second]],
            ["receipts": [first, ["ordinal": 2, "outcome": "sent"]]], ["outcome": "sent"]
        ]
        for change in invalidResults {
            var copy = bound
            let event = try decode(result.merging(change) { _, value in value })
            precondition(!copy.finish(event) && copy.receipts.count == 1)
        }
        let complete = try decode(result)
        var corrected = bound
        corrected.interrupt(awaitingRevision: true)
        precondition(!corrected.finish(complete))
        var paused = bound
        paused.interrupt()
        let pauseEvent = try decode(["event":"progress", "session":"run", "revision":1, "paused":true,
                                     "total":2, "receipts":[first]])
        precondition(paused.observe(pauseEvent))
        let staleReview = try decode(prompt(3, current: 2))
        precondition(!paused.observe(staleReview), "Paused work cannot consume a new prompt before resume")
        precondition(!paused.finish(complete))
        let preparing = try decode(["event": "progress", "session": "run", "revision": 2,
                                   "total": 0, "receipts": [first]])
        precondition(corrected.observe(preparing))
        let suffix = try decode(prompt(2, revision: 2, current: 2))
        precondition(!paused.observe(preparing))
        paused.interrupt(awaitingRevision: true)
        precondition(!paused.observe(staleReview))
        precondition(paused.observe(preparing) && paused.observe(suffix) && paused.review?.current == 2)
        precondition(corrected.observe(suffix) && corrected.review?.rows.first?.ordinal == 2)
        precondition(corrected.consume(corrected.review?.id) != nil)
        precondition(!corrected.finish(complete))
        let revised = try decode(result.merging(["revision": 2]) { _, value in value })
        precondition(corrected.finish(revised))
        precondition(bound.finish(complete) && bound.receipts.count == 2)
    }

    @MainActor static func conversationChecks(_ model: VoiceModel, _ listener: ContinuousListener) async throws {
        precondition(DesktopConversation.choice("The second one.", in: ["Alpha", "Beta"]) == "2")
        precondition(DesktopConversation.choice("other", in: ["A", "B"]) == nil)
        precondition(DesktopConversation.choice("third", in: ["A", "B"]) == nil)
        precondition(DesktopConversation.Capability.intent("What can you do?") == .explain)
        precondition(DesktopConversation.Capability.intent("Type show me your capabilities") == nil)
        let media = "Tell me about your capabilities, then demonstrate and take screenshots and make a video."
        precondition(DesktopConversation.Capability.intent(media) == .demonstrate)
        precondition(DesktopConversation.MediaRequest(media)?.movie == true)
        precondition(DesktopConversation.MediaRequest(media)?.images == 2)
        precondition(DesktopConversation.MediaRequest("Show your capabilities without making a video.") == nil)
        precondition(DesktopConversation.MediaRequest("Do not take screenshots of the demonstration.") == nil)
        precondition(DesktopConversation.MediaRequest("Can you make a video of your capabilities?") == nil)
        precondition(DesktopConversation.MediaRequest("Show your capabilities and tell me how to make a video.") == nil)
        precondition(DesktopConversation.MediaRequest("Make a demo and describe the screenshots.") == nil)
        precondition(DesktopConversation.MediaRequest("Show the demo, then capture two screen shots and a short clip.")?.movie == true)
        precondition(DesktopConversation.MediaRequest("Show me the demo, take a screenshot and explain the video.")?.movie == false)
        precondition(DesktopConversation.MediaRequest("Show me a demo and record a clip.")?.images == 0)
        precondition(DesktopConversation.MediaRequest("Tell me what you can do and take screenshots.")?.images == 2)
        precondition(DesktopConversation.MediaRequest("Show me what you can do take screenshots and make a video")?.images == 2)
        precondition(DesktopConversation.MediaRequest("Explain how to record a demo and take a screenshot") == nil)
        let polite = DesktopConversation.MediaRequest("Could you demonstrate your capabilities, take three screenshots and make a video?")
        precondition(polite?.images == 3 && polite?.movie == true)
        let session = DesktopConversation()
        precondition(VoiceModel.sessionCommand("Actually, resume.") == .resume)
        precondition(VoiceModel.sessionCommand("Wait, instead please confirm.") == .confirm)
        precondition(VoiceModel.sessionCommand("Yeah, click that one please.") == .reference)
        precondition(VoiceModel.sessionCommand("Could you point at this one again?") == .showAgain)
        precondition(VoiceModel.sessionCommand("Please insert our earlier result here.") == .insertResult)
        for other in ["Do not press it", "Click that and delete it", "If so click it",
                      "Type that answer into a form", "Write the result and submit", "Click the other one"] {
            precondition(VoiceModel.sessionCommand(other) == .request)
        }
        precondition(VoiceModel.sessionCommand("What did we do so far?") == .summary)
        precondition(VoiceModel.sessionCommand("Could you recap our progress?") == .summary)
        precondition(VoiceModel.sessionCommand("What did we do yesterday?") == .request)
        let original = session.generation
        session.queue("Read the selection")
        session.invalidate(keepPending: true)
        precondition(session.generation != original && session.pendingGoal == "Read the selection")
        session.invalidate()
        precondition(session.generation != original && session.pendingGoal == nil)
        let box = WindowControl.Bounds(x: 5, y: 6, width: 7, height: 8)
        let mark = TaskGuidance(pid: 42, window_id: 1, launched: 123, bounds: box,
                                window_bounds: box, label: "Toolbar item", role: "button",
                                identity: "old", within: "Toolbar", operation: "point", generation: 7)
        var row = ReviewRow(ordinal: 1, operation: "activate", target: "Toolbar item",
                            effect: "Press", values: "", proof: "Count", classification: .routine,
                            bounds: box, role: "button", identity: "rebound", within: "Toolbar")
        precondition(DesktopConversation.Referent.matches(row, mark: mark))
        row.within = "Another container"
        precondition(!DesktopConversation.Referent.matches(row, mark: mark))
        row.within = "Toolbar"
        row.role = "text"
        precondition(!DesktopConversation.Referent.matches(row, mark: mark))
        model.draft = "Existing workspace draft"
        model.beginComputerConversation()
        precondition(model.conversationActive && model.draft.isEmpty)
        let executable = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
        var authorized = model.options
        authorized.planner = .local
        authorized.localModel = "1234/fixture"
        authorized.reviewMode = .action
        let check = FlowTask(goal: "authorized inspection", target: model.target!, options: authorized,
                             targets: model.targets, controller: executable, identity: "fixture",
                             runtime: Bridge(executable: executable))
        check.permitsRoutine = { _ in true }
        check.permitsTextProposal = { _ in true }
        check.start()
        try await wait { check.stage == .finished }
        precondition(check.sharedWithPlanner && check.verifiedSwitch == "off")
        model.submitComputerTurn("Undo last")
        precondition(model.task == nil && model.conversationReply?.contains("original app") == true)
        model.submitComputerTurn("ineligible turn")
        try await wait { model.task?.stage == .failed }
        precondition(model.task?.receipts.isEmpty == true)
        model.submitComputerTurn("routine turn")
        try await wait { model.task?.stage == .finished }
        precondition(model.task?.receipts.count == 2 && model.task?.plan?.mode == .action)
        let sessionID = model.conversationID
        model.submitComputerTurn("What did you do?")
        precondition(model.task == nil && model.conversationID == sessionID)
        precondition(model.conversationReply == "I activated a control, then activated a control.")

        // New speech after a completed turn starts the next request without
        // forcing the user back through the main pane.
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.speech, model: model)
        listener.receiveConversation(.transcript("risk turn"), model: model)
        try await wait { model.task?.stage == .approval }
        let risk = model.task!
        precondition(risk.plan?.review?.kind == .sensitive && risk.receipts.count == 1)
        let prompt = risk.promptID
        model.submitComputerTurn("Yes.")
        precondition(risk.stage == .approval && risk.promptID == prompt)
        risk.respond(.approve, prompt: prompt)
        try await wait { risk.stage == .finished }
        precondition(risk.receipts.count == 2)

        model.submitComputerTurn("interrupt turn")
        try await wait { model.task?.stage == .approval }
        let pending = model.task!
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.quiet, model: model)
        try await wait { pending.readyForCorrection }
        precondition(pending.receipts.isEmpty)
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.transcript("different request"), model: model)
        try await wait { pending.stage == .finished }
        precondition(pending.plan?.revision == 2 && pending.receipts.count == 2)
        model.submitComputerTurn("Click it.")
        precondition(model.task === pending && !model.error.isEmpty)
        model.submitComputerTurn("What was done?")
        precondition(model.conversationReply?.components(separatedBy: "activated a control").count == 7)

        model.submitComputerTurn("pause race")
        try await wait { model.task?.stage == .approval }
        let racing = model.task!
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.transcript("Pause task."), model: model)
        try await wait { racing.readyForCorrection }
        precondition(racing.plan?.revision == 1 && racing.receipts.isEmpty)
        // Stay on the main actor until the second interruption has landed.
        racing.respond(.resume, text: "different request", prompt: racing.promptID)
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.activity, model: model)
        try await wait { racing.readyForCorrection && racing.plan?.revision == 2 }
        listener.receiveConversation(.transcript("different request"), model: model)
        precondition(racing.receipts.isEmpty && racing.stage == .paused)
        model.submitComputerTurn("cancel that")
        try await wait { racing.stage == .failed }
        model.submitComputerTurn("verified math")
        try await wait { model.task?.stage == .finished }
        model.submitComputerTurn("routine turn")
        try await wait { model.task?.stage == .finished }
        model.submitComputerTurn("Write down the answer from earlier.")
        try await wait { model.task?.stage == .finished }
        precondition(model.task?.goal == "Type 357" && model.task?.options.planner == .offline)
        model.submitComputerTurn("second math")
        try await wait { model.task?.stage == .finished }
        model.submitComputerTurn("Insert that result")
        precondition(model.task == nil && !model.error.isEmpty)
        model.submitComputerTurn("replace scope")
        try await wait { model.task?.stage == .approval }
        let old = model.task!
        model.submitComputerTurn("Actually, Open Fixture")
        try await wait { model.task?.stage == .finished }
        precondition(old.outcome == "cancelled" && old.receipts.isEmpty)
        precondition(model.conversationID == sessionID && model.task?.options.applications == true)
        model.endComputerConversation()
        precondition(model.idle && !model.conversationActive && model.draft == "Existing workspace draft")
        listener.receiveConversation(.transcript("routine turn"), model: model)
        precondition(model.task == nil && model.reviewMode == .plan)

        model.useAutomaticTarget()
        model.beginComputerConversation()
        model.submitComputerTurn("What have you done so far?")
        precondition(model.conversationReply == "I haven't verified any actions yet.")
        let focus = Targets.SpeechFocus.window(.applications, 31)
        precondition(focus.confirmed(against: focus)?.1 == 31)
        precondition(focus.confirmed(against: .window(.browser, 31)) == nil)
        precondition(focus.confirmed(against: .window(.applications, 32)) == nil)
        precondition(Targets.SpeechFocus.unavailable.confirmed(against: focus) == nil)
        model.submitComputerTurn("Type the answer")
        precondition(model.task == nil && !model.error.isEmpty)
        model.submitComputerTurn("Click IT", speechFocus: .unavailable)
        precondition(model.task == nil && !model.error.isEmpty)
        model.submitComputerTurn("In Unknown App, press Save")
        precondition(model.needsTarget && model.task == nil)
        precondition(Targets.windowCommand("Maximize Sample", app: "Sample", running: ["Sample"]) == "Maximize window")
        precondition(Targets.windowCommand("Clear Sam values", app: "Sample", running: ["Sample"]) == "Clear value")
        precondition(Targets.windowCommand("Clear Sam values", app: "Sample", running: ["Sample", "Sampler"]) == nil)
        precondition(Targets.windowCommand("Maximize Sample", app: "Editor", running: ["Editor", "Sample"]) == nil)
        precondition(Targets.launchThenAction("Open Sample and then press Status")?.action == "press Status")
        precondition(Targets.launchThenAction("Open Sample and calculate 10 divided by two.")?.action == "calculate 10 divided by two.")
        precondition(Targets.launchThenAction("Please launch Example. Compute 12 times 9")?.launch == "Please launch Example")
        precondition(Targets.launchThenAction("Open Sample then open Another") == nil)
        precondition(Targets.launchThenAction("Open Sample and Other then press Status") == nil)
        precondition(Targets.launchThenAction("Type open Sample then press Status") == nil)
        model.submitComputerTurn("Show me again.")
        precondition(model.task == nil && !model.error.isEmpty)
        model.submitComputerTurn("Open Sample, then click Details")
        try await wait { model.task?.stage == .failed }
        precondition(model.task?.options.applications == true && model.task?.target == .applications)
        listener.receiveConversation(.transcript("Stop."), model: model)
        precondition(model.idle && !model.conversationActive)
        model.draft = ""
        model.practice()
        print("Desktop conversation • routine, risky, speech, pause, corrected revision, app routing and Stop passed")
    }

    @MainActor static func controllerRecovery(_ model: VoiceModel) async throws {
        setenv("FLOW_FIXTURE_CONTROLLER_DENIED", "1", 1)
        defer { unsetenv("FLOW_FIXTURE_CONTROLLER_DENIED") }
        model.selectMode(.computer)
        try await wait { model.idle && !model.connecting }
        precondition(model.controller == nil && model.error.contains("Accessibility"))
        model.practice()
        model.beginComputerConversation()
        try await wait { !model.connecting }
        model.submitComputerTurn("Open Fixture")
        try await wait { model.task?.stage == .finished }
        model.submitComputerTurn("In Flow Practice, routine turn")
        try await wait { !model.connecting }
        guard model.task == nil && model.error.contains("Accessibility") else {
            print("Denied native turn must explain the missing grant. Got: " + model.error)
            exit(1)
        }
        unsetenv("FLOW_FIXTURE_CONTROLLER_DENIED")
        model.submitComputerTurn("In Flow Practice, routine turn")
        try await wait { !model.connecting }
        guard model.controller != nil, model.task == nil else {
            print("Restored Accessibility must reconnect without replaying input. Got: " + model.error)
            exit(1)
        }
        model.submitComputerTurn("In Flow Practice, routine turn")
        try await wait { model.task?.stage == .finished }
        precondition(model.task?.receipts.count == 2)
        model.endComputerConversation()
        print("After launch, missing controller access is explained and restored without replaying input")
    }

    @MainActor static func main() async throws {
        if CommandLine.arguments.dropFirst().first == "desktop" { return try peer() }
        try validatePrompts()
        let executable = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
        let domain = "app.aihq.flow.plans." + UUID().uuidString
        let defaults = UserDefaults(suiteName: domain)!
        defer { defaults.removePersistentDomain(forName: domain) }
        precondition(ReviewMode.load(from: defaults) == .plan)
        defaults.set("installed", forKey: "other")
        precondition(ReviewMode.load(from: defaults) == .plan)
        defaults.set("false", forKey: "computer.approveEachAction")
        precondition(ReviewMode.load(from: defaults) == .action)
        defaults.removeObject(forKey: "computer.approveEachAction")
        let targets = Targets(practiceExecutable: URL(fileURLWithPath: "/bin/cat"), runningApps: { [] })
        let model = VoiceModel(executable: executable, defaults: defaults, targets: targets)
        await checkAI(model, defaults, executable)
        precondition(model.reviewMode == .plan)
        let listener = ContinuousListener(executable: executable)
        defer { listener.stop(); model.shutdown() }
        try await controllerRecovery(model)
        model.practice()
        try await conversationChecks(model, listener)
        // The default CLI is unavailable. Exact commands still reach the helper.
        precondition(model.options.planner == .cli && model.options.provider.isEmpty)
        model.startBrowserSession()
        precondition(model.task == nil)
        let surfaces = [(VoiceModel.Surface.tasks, "start"), (.buttons, "computer"), (.browser, "browser")]
        for (surface, op) in surfaces {
            model.selectSurface(surface)
            if surface == .tasks {
                model.record()
                try await wait { model.phase == .recording }
                model.finish()
                try await wait { model.idle }
                precondition(model.text == spokenGoal && model.task == nil && !model.autoSendPending)
            } else {
                model.draft = op
            }
            model.submit()
            let task = model.task!
            try await wait { task.stage == .approval }
            precondition(task.plan?.mode == .plan && task.plan?.review?.kind == .plan)
            precondition(task.plan?.review?.rows.count == 2)
            precondition(!task.sharedWithPlanner)
            if surface == .tasks {
                precondition(task.options.provider.isEmpty)
                model.providers.refresh()
                try await wait { model.options.provider == "codex" }
                precondition(task.stage == .approval && task.options.provider.isEmpty)
            } else {
                precondition(task.options.provider == "codex")
            }
            task.respond(.approve, prompt: task.promptID)
            try await wait { task.stage == .finished }
            precondition(task.title == "Verified" && task.receipts.count == 2)
            model.dismissTask()

            model.setApproveEachAction(true)
            let restarted = VoiceModel(executable: executable, defaults: defaults)
            precondition(restarted.reviewMode == .action)
            restarted.shutdown()
            if surface == .browser {
                model.draft = "unsent draft"
                model.startBrowserSession()
                precondition(model.task == nil && model.text == "unsent draft")
                model.draft = ""
                model.startBrowserSession()
                let commands = model.task!
                try await wait { commands.stage == .question }
                precondition(commands.browserSession && commands.plan == nil)
                precondition(commands.target == .browser && commands.options.browser)
                precondition(commands.options.provider == "offline")
                precondition(!commands.options.allowSwitch && !commands.options.localVision)
                precondition(!commands.sharedWithPlanner)
                commands.respond(.answer, text: "New tab", prompt: UUID())
                precondition(commands.stage == .question)
                commands.respond(.answer, text: "Finish", prompt: commands.promptID)
                try await wait { commands.stage == .finished }
                precondition(commands.status == "Temporary browser closed")
                model.dismissTask()
                precondition(model.options.provider == "codex" && model.reviewMode == .action)
            }
            model.draft = "manual"
            model.submit()
            let manual = model.task!
            try await wait { manual.stage == .approval }
            precondition(manual.plan?.mode == .action && manual.plan?.review?.kind == .action)
            precondition(manual.plan?.review?.rows.count == 2)
            let id = manual.promptID
            manual.respond(.approve, prompt: id)
            try await wait { manual.stage == .approval && manual.promptID != id }
            precondition(manual.receipts.count == 1 && manual.plan?.reviewed[1]?.target == "Blue")
            manual.respond(.approve, prompt: id)
            precondition(manual.stage == .approval)
            manual.respond(.deny, prompt: manual.promptID)
            try await wait { manual.stage == .failed }
            precondition(manual.status == "Denied" && manual.receipts.count == 1)
            model.dismissTask()
            model.setApproveEachAction(false)
        }
        print("A3 • All three surfaces, plan approval, per-action preference, stale rejection and denial passed")
        precondition(ReviewMode.load(from: defaults) == .plan)
        for (surface, kind) in surfaces {
            for goal in ["legacy", "mixed", "old result"] {
                model.options.vision = true
                model.options.localVision = true
                model.options.allowSwitch = true
                model.options.windowID = 123
                model.replayTask(goal, kind: kind)
                precondition(model.surface == surface && model.task == nil)
                precondition(model.options.planner == .cli && model.options.windowID == nil)
                precondition(!model.options.localVision && !model.options.vision && !model.options.allowSwitch)
                model.submit()
                let replay = model.task!
                try await wait { replay.stage == .failed }
                precondition(replay.status.contains("Unexpected") && replay.plan?.mode == .plan)
                precondition(replay.plan?.review == nil && replay.actions.isEmpty && replay.receipts.isEmpty)
                precondition(replay.cleanupWarning == nil)
                model.dismissTask()
            }
        }
        print("History replay rejects unversioned approvals, mixed prompts and unbound results on all surfaces")
        model.selectSurface(.tasks)
        model.options.planner = .local
        model.options.localModel = "1234/fixture"
        model.options.allowSwitch = true
        model.options.vision = true
        model.options.localVision = true
        model.options.selectWindow(123)
        precondition(!model.options.localVision && !model.options.vision && !model.options.allowSwitch)
        model.options.selectWindow(nil)
        for goal in ["share exit", "rejected", "uncertain"] {
            model.draft = goal
            model.submit()
            let task = model.task!
            try await wait { task.stage == .approval }
            precondition(task.plan?.review?.kind == (goal == "share exit" ? .share : .plan))
            task.respond(.approve, prompt: task.promptID)
            try await wait { task.stage == .failed }
            precondition((task.cleanupWarning != nil) == (goal == "uncertain"))
            if goal == "rejected" { precondition(task.status == "Rejected before input") }
            model.dismissTask()
        }
        for goal in lostPeer + ["revoke", "disclose"] {
            let lost = lostPeer.contains(goal)
            model.options.vision = !lost
            model.options.allowSwitch = goal != "revoke"
            model.draft = goal
            model.submit()
            let task = model.task!
            precondition(!model.options.vision && !model.options.allowSwitch)
            precondition(task.options.requestsPlannerImage == !lost && !task.options.localVision)
            try await wait { task.plan?.review?.kind == .share }
            precondition(task.plan?.review?.plannerImage == !lost)
            if goal == "revoke" {
                model.stopSharing()
                try await wait { task.stage == .failed }
                precondition(task.status == "Revoked" && task.undoableStep == nil)
                model.dismissTask()
                continue
            }
            task.respond(.approve, prompt: task.promptID)
            try await wait { task.plan?.review?.kind == .sensitive }
            precondition(task.sharedWithPlanner)
            let switching = task.promptID
            precondition(task.plan?.review?.rows.first?.operation == "switch_app")
            task.respond(.approve, prompt: switching)
            try await wait { task.stage == .approval && task.promptID != switching }
            precondition(task.plan?.previousScope == "Sample window" && task.plan?.review?.scope == "Atlas window")
            task.respond(.approve, prompt: switching)
            precondition(task.stage == .approval)
            task.respond(.approve, prompt: task.promptID)
            if lost {
                try await wait { task.stage == .failed }
                precondition(task.status.contains("Action unconfirmed"))
                precondition(task.cleanupWarning?.contains("held keys") == true)
                precondition(task.cleanupWarning?.contains("partially completed") == true)
                precondition(task.plan?.undoOrdinal == 1 && task.receipts.count == 1 && task.undoableStep == nil)
                model.reviewUndo(for: task)
                precondition(model.task === task)
                model.dismissTask()
                continue
            }
            try await wait { task.stage == .finished }
            precondition(task.undoableStep == 1 && task.stack?.latest(redo: false) == "fixture inverse")
            model.reviewUndo(for: task)
            let inverse = model.task!
            precondition(inverse !== task && inverse.redo == false && inverse.stage == .review)
            model.reviewUndo(for: task)
            precondition(inverse === model.task)
            model.dismissTask()
        }
        print("Per-task layout disclosure, revocation, switch scope, independent review and Undo offer passed")
        print("A22 • Lost peer or missing receipts preserve verified steps, warn and suppress Undo")
        model.selectSurface(.browser)
        model.options.planner = .offline
        for text in ["stale", "partial", "replan"] {
            model.draft = text
            model.submit()
            let task = model.task!
            try await wait { task.stage == .approval }
            if text == "replan" {
                let old = task.promptID
                task.respond(.replan, text: "Changed instructions", prompt: old)
                try await wait { task.stage == .approval && task.promptID != old }
                precondition(task.plan?.revision == 2 && task.goal == "Changed instructions")
            }
            task.respond(.approve, prompt: task.promptID)
            if text == "replan" {
                try await wait { task.stage == .finished }
            } else {
                try await wait { task.stage == .failed }
                precondition(task.status.contains("Unexpected") && task.receipts.count == 1 && task.title != "Verified")
            }
            model.dismissTask()
        }
        print("Bound terminal receipts, stale session rejection and direct replan passed")
        model.selectSurface(.tasks)
        for text in ["change", "edit mode", "cannot continue"] {
            let editing = text == "edit mode"
            model.setApproveEachAction(editing)
            model.draft = text
            model.submit()
            let task = model.task!
            try await wait { task.stage == .approval }
            task.respond(.approve, prompt: task.promptID)
            try await wait { task.receipts.count == 1 && (!editing || task.stage == .approval) }
            let old = task.promptID
            model.setApproveEachAction(!editing)
            if text == "cannot continue" {
                try await wait { task.stage == .failed }
            } else {
                try await wait { task.stage == .paused }
                precondition(task.receipts.count == 1 && task.plan?.mode == (editing ? .action : .plan))
                task.respond(.resume, text: editing ? "Click Green" : "")
                try await wait { task.stage == .approval }
                precondition(task.plan?.mode == (editing ? .plan : .action) && task.plan?.revision == 2)
                precondition(task.plan?.review?.rows.map(\.target) == ["Green"] && task.receipts.count == 1)
                task.respond(.approve, prompt: old)
                precondition(task.stage == .approval)
                task.respond(.approve, prompt: task.promptID)
                try await wait { task.stage == .finished }
            }
            precondition(task.cleanupWarning == nil)
            model.dismissTask()
            precondition(model.draft.isEmpty)
            model.setApproveEachAction(false)
        }
        for text in ["unknown cleanup", "missing cleanup"] {
            model.draft = text
            model.submit()
            let task = model.task!
            try await wait { task.stage == .approval }
            task.respond(.pause, prompt: task.promptID)
            try await wait { task.stage == .failed }
            precondition(task.cleanupWarning?.contains("held keys") == true)
            model.dismissTask()
        }
        print("Mode changes preserve the verified prefix. Missing and uncertain cleanup prevent resume.")
        model.selectSurface(.browser)
        for text in ["question", "share", "sent", "visual"] {
            if text == "share" {
                model.options.planner = .local
                model.options.localModel = "1234/fixture"
            }
            model.options.localVision = text == "visual"
            model.draft = text
            model.submit()
            let task = model.task!
            precondition(!model.options.localVision)
            if text == "visual" {
                try await wait { task.stage == .approval }
                model.disableLocalVision()
                try await wait { task.stage == .failed }
                precondition(task.status == "Revoked")
            } else {
                if text == "question" {
                    try await wait { task.stage == .question }
                    precondition(task.plan?.review?.choices == ["One", "Two"])
                    task.respond(.answer, text: "2", prompt: task.promptID)
                }
                if text == "share" {
                    try await wait { task.plan?.review?.kind == .share }
                    task.respond(.approve, prompt: task.promptID)
                    try await wait { task.plan?.review?.kind == .sensitive }
                }
                try await wait { task.stage == .approval }
                task.respond(.approve, prompt: task.promptID)
                try await wait { task.stage == .finished }
                precondition(task.title == (text == "sent" ? "Sent to app" : "Verified"))
            }
            model.dismissTask()
            model.setApproveEachAction(false)
        }
        model.draft = "speech"
        model.submit()
        let task = model.task!
        try await wait { task.stage == .approval }
        let old = task.promptID
        listener.start(model)
        try await wait { listener.holding && task.stage == .paused }
        listener.finishTurn()
        try await wait { listener.reply == "approve" && !listener.holding }
        listener.submit(.approve, old, listener.reply)
        precondition(task.stage == .paused && model.reviewMode == .plan)
        listener.reply = ""
        precondition(task.stage == .paused)
        task.respond(.resume)
        try await wait { task.stage == .approval }
        task.respond(.approve, prompt: old)
        precondition(task.stage == .approval)
        listener.finishTurn()
        try await wait { !listener.active && task.stage == .failed }
        precondition(task.status == "Stopped")
        print("A12 • Speech onset revocation, reviewed transcript, discard, fresh review and Stop passed")

        let bridge = Bridge(executable: executable)
        var interrupted = false
        bridge.start(["protocol": 2, "op": "start", "text": "busy"]) { event in
            if event.event == .progress {
                bridge.send(["blocked": String(repeating: "a", count: 1_000_000)])
                Task {
                    try? await Task.sleep(for: .milliseconds(80))
                    bridge.interrupt()
                }
            } else { interrupted = event.text == "Interrupted" }
        }
        try await wait { interrupted }
        print("A22 • Swift private interruption overtook a blocked ordinary writer")
    }
}

extension TaskPlanTests {
    @MainActor static func checkAI(_ model: VoiceModel, _ defaults: UserDefaults, _ executable: URL) async {
        func save(_ choice: ComputerAI, key: String = "", delete: Bool = false) async -> Bool {
            await withCheckedContinuation { reply in
                model.saveComputerAI(choice, key: key, delete: delete) { reply.resume(returning: $0 == nil) }
            }
        }
        precondition(model.computerAI == ComputerAI())
        model.options.vision = true
        model.options.allowSwitch = true
        model.options.localVision = true
        let local = ComputerAI(planner: .local, localModel: "1234/fixture")
        let saved = await save(local)
        precondition(saved && model.options.provider == "local:1234/fixture")
        precondition(!model.options.localVision && !model.options.vision && !model.options.allowSwitch)
        let invalid = await save(ComputerAI(planner: .local, localModel: "0/missing"))
        precondition(!invalid && ComputerAI.load(from: defaults) == local)
        let byok = ComputerAI(planner: .byok, apiHost: "Provider.example", apiModel: "test/model")
        let missing = await save(byok)
        precondition(!missing && model.computerAI == local)
        let stored = await save(byok, key: "fixture-credential")
        precondition(stored && !model.options.supportsImages)
        let settings = String(decoding: defaults.data(forKey: ComputerAI.preference)!, as: UTF8.self)
        precondition(!settings.contains("fixture-credential"))
        let restarted = VoiceModel(executable: executable, defaults: defaults)
        precondition(restarted.options.provider == "byok:provider.example/test/model")
        precondition(restarted.options.reviewLabel == "provider.example · test/model")
        restarted.shutdown()
        let removed = await save(byok, delete: true)
        precondition(removed && model.options.planner == .offline)
        precondition(ComputerAI.load(from: defaults).planner == .offline)
        defaults.set("bad encoding", forKey: ComputerAI.preference)
        precondition(ComputerAI.load(from: defaults).planner == .offline)
        let reset = await save(ComputerAI())
        precondition(reset && ComputerAI.load(from: defaults).planner == .cli)
        print("Local-first AI preferences, isolated key operations, no key in preferences and no silent provider switch passed")
    }
}
