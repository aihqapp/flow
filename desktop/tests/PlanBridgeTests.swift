import Foundation

// Exercise Swift framing and prompt validation against the bundled Rust
// protocol. The only controller is a temporary copy of the counter fixture.
@main
enum PlanBridgeTests {
    @MainActor static func wait(_ done: () -> Bool) async throws {
        for _ in 0..<600 {
            if done() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        preconditionFailure("Swift/Rust plan bridge timed out")
    }

    @MainActor static func main() async throws {
        let env = ProcessInfo.processInfo.environment
        precondition(env["ISOLATED_COUNTER"] == "1" && env["HOME"] == env["FLOW_ENGINE_DIR"])
        let dir = URL(fileURLWithPath: env["HOME"]!)
        let controller = dir.appendingPathComponent("counter")
        let bridge = Bridge(executable: URL(fileURLWithPath: CommandLine.arguments[1]))
        defer { bridge.cancel() }
        // Exercise calls that omit every plan-specific field. An empty
        // goal prevents any real input even if the wrong handler ran.
        for request: [String: Any] in [
            ["op": "start", "pid": 42, "provider": "offline", "text": "",
             "allow_switch": false, "vision": false, "controller": controller.path, "identity": ""],
            ["op": "computer", "pid": 42, "text": "", "controller": controller.path, "identity": ""],
            ["op": "browser", "text": "", "provider": "offline"]
        ] {
            var rejected = false
            bridge.start(request) { event in
                precondition(event.event == .error && event.text == "Invalid v2 task.")
                rejected = true
            }
            try await wait { rejected }
        }
        var identity: String?
        bridge.start(["op": "controller", "controller": controller.path]) { reply in
            precondition(reply.event == .ready)
            identity = reply.identity
        }
        try await wait { identity != nil }
        var plan = TaskPlan(mode: .plan)
        var reviews = 0
        var cleanup = [InputCleanup]()
        var done = false
        let request: [String: Any] = [
            "op": "start", "pid": 42, "provider": "offline", "text": "Click Blue, then click Green",
            "protocol": 2, "review_mode": "plan", "allow_switch": false, "vision": false,
            "local_vision": false, "controller": controller.path, "identity": identity!
        ]
        bridge.start(request) { event in
            switch event.event {
            case .progress:
                precondition(plan.observe(event))
                if event.paused == true {
                    precondition(plan.total == 2)
                    var reply = plan.binding!
                    if reviews == 1 {
                        precondition(cleanup == [.neverStarted] && plan.receipts.isEmpty)
                        reply["op"] = "replan"
                        reply["text"] = "Click Green, then click Blue"
                        plan.requestMode(.action)
                    } else {
                        precondition(cleanup == [.neverStarted, .released] && plan.receipts.count == 1)
                        reply["op"] = "resume"
                        plan.requestMode(.plan)
                    }
                    reply["review_mode"] = plan.pendingMode!.rawValue
                    plan.interrupt(awaitingRevision: true)
                    bridge.send(reply)
                }
            case .review:
                precondition(plan.observe(event))
                let review = plan.review!
                reviews += 1
                let targets = review.rows.map(\.target)
                switch reviews {
                case 1: precondition(review.kind == .plan && targets == ["Blue", "Green"])
                case 2: precondition(review.kind == .action && targets == ["Green", "Blue"])
                case 3: precondition(review.kind == .action && review.current == 2 && targets == ["Blue"])
                case 4: precondition(review.kind == .plan && review.current == 2 && targets == ["Blue"])
                default: preconditionFailure("Unexpected repeated approval")
                }
                if reviews == 1 || reviews == 3 {
                    var reply = plan.binding!
                    reply["op"] = "pause"
                    bridge.interrupt { cleanup.append($0) }
                    plan.interrupt()
                    bridge.send(reply)
                } else {
                    var reply = plan.consume(review.id)!
                    reply["op"] = "decide"
                    reply["decision"] = "approve"
                    bridge.send(reply)
                }
            case .result:
                precondition(plan.finish(event))
                precondition(event.outcome == "verified" && plan.receipts.count == 2)
                done = true
            default: preconditionFailure("Unexpected plan result: \(event.text ?? "unknown")")
            }
        }
        try await wait { done }
        let trace = try String(contentsOf: dir.appendingPathComponent("trace"), encoding: .utf8)
        precondition(reviews == 4 && trace == "1 1\n0 1\n")
        print("Swift/Rust plan review, cleanup receipts, replan and mode change after a verified effect passed")

        let log = dir.appendingPathComponent("trace")
        for pointing in [true, false] {
            var turn = request
            turn["review_mode"] = "action"
            turn["conversation"] = true
            turn["window_id"] = 17
            turn["text"] = pointing ? "Point to Green" : "Click Blue, then click Green"
            var actions = TaskPlan(mode: .action)
            var routineDecisions = 0
            var completed = false
            bridge.start(turn) { event in
                switch event.event {
                case .progress: precondition(actions.observe(event))
                case .review:
                    precondition(!pointing && actions.observe(event))
                    let review = actions.review!
                    precondition(review.kind == .action && review.current == routineDecisions + 1)
                    precondition(review.rows.first?.routine_eligible == true)
                    var reply = actions.consume(review.id)!
                    reply["op"] = "decide"
                    reply["decision"] = "routine"
                    routineDecisions += 1
                    bridge.send(reply)
                case .result:
                    precondition(actions.finish(event) && event.outcome == "verified")
                    precondition(event.guidance?.label == "Green" && event.guidance?.window_id == 17)
                    precondition(event.guidance?.bounds.y == 75)
                    completed = true
                default: preconditionFailure("Unexpected conversation result: \(event.text ?? "unknown")")
                }
            }
            try await wait { completed }
            let actual = try String(contentsOf: log, encoding: .utf8)
            precondition(routineDecisions == (pointing ? 0 : 2))
            precondition(actual == (pointing ? trace : trace + "0 1\n1 1\n"))
        }
        print("Conversation bridge verified point without input, two routine effects in order and final native guidance")
    }
}
