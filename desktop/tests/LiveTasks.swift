import ApplicationServices
import AppKit

// Only the disposable Practice window is eligible. Provider access is disabled.
@main @MainActor
enum LiveTasks {
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ description: String) { self.description = description }
    }

    static func wait(_ description: String, until ready: () throws -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(12)
        repeat {
            if try ready() { return }
            try await Task.sleep(for: .milliseconds(50))
        } while ContinuousClock.now < deadline
        throw Failure("Timed out waiting for " + description)
    }

    // Read the owned fixture independently of both Rust processes.
    static func verify(_ model: VoiceModel, _ app: TargetApp, count: Int, order: String? = nil) async throws {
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
            while let node = queue.popLast() {
                var pid: pid_t = 0
                guard AXUIElementGetPid(node, &pid) == .success, pid == app.id else { return false }
                let role = attribute(node, kAXRoleAttribute) as? String
                let value = attribute(node, kAXValueAttribute) as? String
                if role == kAXStaticTextRole, let value { values.append(value) }
                queue += attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []
            }
            return values.contains(String(count)) && (order.map(values.contains) ?? true)
        }
    }

    static func expect(_ task: FlowTask, _ stage: FlowTask.Stage) async throws {
        try await wait(stage.rawValue) {
            if task.stage == stage { return true }
            if [.failed, .finished, .approval, .question].contains(task.stage) {
                throw Failure("Unexpected \(task.stage.rawValue). \(task.status)")
            }
            return false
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

        model.providers.refresh()
        try await wait("default planner discovery") { !model.providers.busy }
        guard model.reviewMode == .plan,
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
    }

    static func main() async {
        do { try await run() }
        catch {
            FileHandle.standardError.write(Data("Live task check failed. \(error)\n".utf8))
            exit(1)
        }
    }
}
