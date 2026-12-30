import ApplicationServices
import AppKit

// Only our disposable test windows are eligible. The optional Codex pass
// shares this fixture's AX outline and synthetic speech transcript, never audio.
@main @MainActor
enum LiveTasks {
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ description: String) { self.description = description }
    }

    static func wait(_ description: String, until ready: () throws -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(ProcessInfo.processInfo.environment["FLOW_TEST_CODEX"] == "1" ? 105 : 12)
        repeat {
            if try ready() { return }
            try await Task.sleep(for: .milliseconds(50))
        } while ContinuousClock.now < deadline
        throw Failure("Timed out waiting for " + description)
    }

    // Read the owned fixture independently of both Rust processes.
    static func verify(_ model: VoiceModel, _ app: TargetApp, count: Int, order: String? = nil,
                       note: String? = nil) async throws {
        let root = AXUIElementCreateApplication(app.id)
        func attribute(_ node: AXUIElement, _ key: String) -> CFTypeRef? {
            var value: CFTypeRef?
            guard AXUIElementCopyAttributeValue(node, key as CFString, &value) == .success else { return nil }
            return value
        }
        try await wait("Flow Practice to show count \(count) and expected contents") {
            guard model.targets.isCurrent(app) else { throw Failure("Flow Practice exited") }
            guard let windows = attribute(root, kAXWindowsAttribute) as? [AXUIElement], windows.count == 1 else { return false }
            var queue = windows
            var values = [String]()
            var field: String?
            while let node = queue.popLast() {
                var pid: pid_t = 0
                guard AXUIElementGetPid(node, &pid) == .success, pid == app.id else { return false }
                let role = attribute(node, kAXRoleAttribute) as? String
                let value = attribute(node, kAXValueAttribute) as? String
                if role == kAXStaticTextRole, let value { values.append(value) }
                if role == kAXTextFieldRole { field = value }
                queue += attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []
            }
            return values.contains(String(count)) && (order.map(values.contains) ?? true)
                && (note == nil || note == field)
        }
    }

    static func expect(_ task: FlowTask, _ stage: FlowTask.Stage, action: String? = nil) async throws {
        try await wait(stage.rawValue) {
            if task.stage == stage { return true }
            if [.failed, .finished, .approval, .question].contains(task.stage) {
                throw Failure("Unexpected \(task.stage.rawValue). \(task.status)")
            }
            return false
        }
        if let action {
            guard task.actions.count == 1, let item = task.actions.first,
                  (item.name + " " + item.details + " " + task.status).contains(action) else {
                throw Failure("Missing expected review for " + action)
            }
        }
    }

    static func run() async throws {
        let model = VoiceModel(targets: Targets(runningApps: { [] }))
        defer { model.shutdown() }
        model.selectMode(.computer)
        try await wait("controller") { !model.connecting }
        guard model.controller != nil else { throw Failure(model.error) }
        model.practice()
        guard let app = model.target, app.isPractice else { throw Failure(model.error) }
        try await verify(model, app, count: 0)

#if FLOW_COMPUTER_PLANS
        model.providers.refresh()
        try await wait("default planner discovery") { !model.providers.busy }
        guard model.reviewMode == .plan, model.options.usesPlan,
              model.options.planner == .cli, model.options.provider == "codex" else {
            throw Failure("A new profile must start with plan approval and the fixture CLI")
        }
        model.draft = "Click Blue, then click Green"
        model.submit()
        guard let task = model.task, task.target == app, task.options.planner == .cli,
              !task.options.allowSwitch, !task.options.vision, !task.options.localVision else {
            throw Failure("Expected the default local-first setup for the disposable Practice app")
        }
        try await expect(task, .approval)
        guard let review = task.plan?.review, review.kind == .plan,
              review.rows.map(\.target) == ["Blue", "Green"],
              review.rows.allSatisfy({ $0.operation == "activate" && $0.classification == .routine }),
              model.targets.isCurrent(app) else { throw Failure("Unexpected Practice plan") }
        try await verify(model, app, count: 0)
        task.respond(.approve, prompt: task.promptID)
        try await expect(task, .finished)
        guard !task.sharedWithPlanner, task.plan?.receipts.map(\.outcome) == ["verified", "verified"] else {
            throw Failure("Expected two verified presses")
        }
        try await verify(model, app, count: 2, order: "Blue → Green")
        print("Live Practice passed with one plan approval, two verified presses and independent AX readback.")
        model.dismissTask()
        model.draft = "Please check whether Banner alerts is on"
        model.submit()
        guard let proposal = model.task else { throw Failure("Expected a new Practice task") }
        try await expect(proposal, .approval)
        guard let sharing = proposal.plan?.review, sharing.kind == .share,
              sharing.reason.contains("Codex"), !proposal.sharedWithPlanner else {
            throw Failure("Expected a disclosure for the selected provider")
        }
        proposal.respond(.deny, prompt: proposal.promptID)
        try await expect(proposal, .failed)
        guard !proposal.sharedWithPlanner && proposal.receipts.isEmpty else {
            throw Failure("Denying a proposal must not send data or perform actions")
        }
        try await verify(model, app, count: 2, order: "Blue → Green")
        print("Open-ended Practice goal requested the fixture CLI automatically. Declining left the app unchanged.")
#else
        if ProcessInfo.processInfo.environment["FLOW_TEST_CODEX"] == "1" {
            let file = URL(fileURLWithPath: CommandLine.arguments[1])
            let speech = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any]
            guard let text = speech?["text"] as? String, text.lowercased().contains("blue"),
                  text.lowercased().contains("green") else { throw Failure("Unexpected voice transcript") }
            model.providers.refresh()
            try await wait("Codex selection") { !model.providers.busy }
            guard model.defaultProvider?.id == "codex" else {
                throw Failure("The opt-in Codex check requires Codex as the selected CLI.")
            }
            model.options.planner = .cli
            model.draft = text
            model.submit()
            guard let task = model.task, task.stage == .review, task.target == app,
                  !task.options.allowSwitch, !task.options.vision else { throw Failure("Missing Codex review") }
            task.start()
            for color in ["Blue", "Green"] {
                try await expect(task, .approval, action: color)
                guard task.actions.first?.details.hasPrefix("Press \"\(color)\" (c") == true,
                      task.status.contains("PID \(app.id) "), model.targets.isCurrent(app)
                else { throw Failure("Refusing an unexpected action") }
                task.respond(.approve, prompt: task.promptID)
            }
            try await expect(task, .finished)
            try await verify(model, app, count: 2, order: "Blue → Green")
            print("Live Flow Voice file transcription → Codex → Rust controller passed. Verified Blue → Green.")
            return
        }

        func start(_ goal: String) throws -> FlowTask {
            model.draft = goal
            model.submit()
            guard let task = model.task, task.stage == .review, task.target == app,
                  task.options.provider == "offline", !task.options.vision, !task.options.allowSwitch,
                  model.targets.isCurrent(app) else { throw Failure("Missing scoped offline review") }
            task.start()
            return task
        }

        model.listControls()
        try await wait("numbered buttons") { model.idle }
        guard let blue = model.controls.first(where: { $0.name == "Blue" }) else { throw Failure(model.error) }
        model.draftControl(blue)
        guard model.draft == "Click control \(blue.ref) Blue" else { throw Failure("Incorrect control draft") }
        let cancelled = try start(model.draft)
        try await expect(cancelled, .approval, action: "Blue")
        cancelled.stop()
        try await expect(cancelled, .failed)
        model.dismissTask()
        try await verify(model, app, count: 0)

        model.watchText = "Blue → Green"
        model.startWatch()
        try await wait("a scoped window watch") { model.watches.first?.state == .watching }
        let sequence = try start("Click Blue, then click Reset")
        try await expect(sequence, .approval, action: "Blue")
        let stale = sequence.promptID
        sequence.respond(.approve, prompt: stale)
        try await expect(sequence, .approval, action: "Reset")
        try await verify(model, app, count: 1, order: "Blue")
        sequence.respond(.pause, prompt: sequence.promptID)
        try await expect(sequence, .paused)
        sequence.respond(.resume, text: "Click Green, then Set Note to hello")
        try await expect(sequence, .approval, action: "Green")
        sequence.respond(.approve, prompt: stale)
        guard sequence.stage == .approval else { throw Failure("Stale approval accepted") }
        sequence.respond(.approve, prompt: sequence.promptID)
        try await expect(sequence, .approval, action: "hello")
        try await verify(model, app, count: 2, order: "Blue → Green", note: "")
        sequence.respond(.approve, prompt: sequence.promptID)
        try await expect(sequence, .finished)
        try await verify(model, app, count: 2, order: "Blue → Green", note: "hello")
        try await wait("the matching watch") { model.watches.first?.state == .matched }
        model.dismissTask()
        for (redo, value) in [(false, ""), (true, "hello")] {
            model.undoLast(redo: redo)
            guard let inverse = model.task, inverse.redo == redo else { throw Failure("Missing global undo review") }
            inverse.start()
            try await expect(inverse, .approval, action: "Note")
            guard inverse.status.contains("PID \(app.id) ") else {
                throw Failure("Wrong undo target")
            }
            inverse.respond(.approve, prompt: inverse.promptID)
            try await expect(inverse, .finished)
            try await verify(model, app, count: 2, order: "Blue → Green", note: value)
            model.dismissTask()
        }
        print("Restored the empty Note and redid the edit across task processes.")
        try await verifyInput(model, practice: app)
        print("Live Flow Tasks passed. Cancelled at zero, then Blue → Green, watch and Note verified.")
#endif
    }

    static func verifyInput(_ model: VoiceModel, practice: TargetApp) async throws {
        let fixture = Process()
        let input = Pipe(), output = Pipe()
        fixture.executableURL = Bundle.main.bundleURL.appending(path: "input/FlowInputTest")
        fixture.standardInput = input
        fixture.standardOutput = output
        try fixture.run()
        defer {
            if fixture.isRunning { fixture.terminate() }
            fixture.waitUntilExit()
        }
        let pid = fixture.processIdentifier
        let root = AXUIElementCreateApplication(pid)
        try await wait("input window") {
            guard fixture.isRunning else { throw Failure("Input fixture exited") }
            let rows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                  kCGNullWindowID) as? [[String: Any]]
            guard rows?.contains(where: {
                $0["kCGWindowOwnerPID"] as? Int32 == pid && $0["kCGWindowLayer"] as? Int == 0
                    && $0["kCGWindowOwnerName"] as? String == "FlowInputTest"
            }) == true else { return false }
            var windows: CFTypeRef?
            return AXUIElementCopyAttributeValue(root, kAXWindowsAttribute as CFString, &windows) == .success
                && (windows as? [AXUIElement])?.count == 1
        }
        let steps = [
            ("Focus FlowInputTest", "Switch to"),
            ("Press shift+left", "shift+left"),
            ("Type sample", "Type \"sample\""),
            ("Move to 55 65", "Move pointer at (55, 65)"),
            ("Click at 80 90", "Click at (80, 90)"),
            ("Double click at 120 90", "Double-click at (120, 90)"),
            ("Right click at 140 90", "Right-click at (140, 90)"),
            ("Drag from 100 100 to 180 180", "Drag at (100, 100) to (180, 180)"),
            ("Scroll down", "Scroll horizontally")
        ]
        model.options.allowSwitch = true
        model.draft = steps.map { $0.0 }.joined(separator: " then ")
        model.submit()
        guard let task = model.task, task.stage == .review, task.target == practice,
              task.options.provider == "offline", !task.options.vision, task.options.allowSwitch,
              model.targets.isCurrent(practice) else { throw Failure("Missing input test review") }
        task.start()
        for (_, action) in steps {
            try await expect(task, .approval, action: action)
            guard fixture.isRunning, task.status.contains("PID \(pid) ") else {
                throw Failure("Refusing action outside the input fixture")
            }
            if action != "Switch to" {
                var frontmost: CFTypeRef?
                guard AXUIElementCopyAttributeValue(root, kAXFrontmostAttribute as CFString, &frontmost) == .success,
                      frontmost as? Bool == true else { throw Failure("Window did not gain focus") }
            }
            task.respond(.approve, prompt: task.promptID)
        }
        try await expect(task, .finished)
        try input.fileHandleForWriting.close()
        fixture.waitUntilExit()
        let events = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
            .split(separator: "\n").map(String.init)
        let expected = ["shift-left", "move 55 65", "typed", "down 80 90", "up 80 90",
                        "down 120 90", "up 120 90", "double 120 90", "up 120 90",
                        "right-down 140 90", "right-up 140 90", "down 100 100"]
        guard events.starts(with: expected),
              events.suffix(3) == ["drag 180 180", "up 180 180", "scroll-down"]
        else { throw Failure("Unexpected fixture events \(events)") }
        try await verify(model, practice, count: 2, order: "Blue → Green", note: "hello")
        print("Verified cross-app focus, shortcut, typing, pointer events, drag and scroll in a second disposable window.")
    }

    static func main() async {
        do { try await run() }
        catch {
            FileHandle.standardError.write(Data("Live task check failed. \(error)\n".utf8))
            exit(1)
        }
    }
}
