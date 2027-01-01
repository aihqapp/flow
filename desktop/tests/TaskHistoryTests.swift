import Foundation

// Each call goes through Bridge to a new desktop process. Use a private,
// disposable data directory, even when invoked outside desktop/test.sh.
@main
enum TaskHistoryTests {
    @MainActor
    static func wait(_ ready: () -> Bool) async throws {
        for _ in 0..<500 {
            if ready() { return }
            try await Task.sleep(nanoseconds: 10_000_000)
        }
        fatalError("Flow did not respond")
    }

    @MainActor
    static func main() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: dir) }
        let data = dir.appendingPathComponent("temporary").path
        precondition(setenv("FLOW_DATA_DIR", data, 1) == 0)
        precondition(ProcessInfo.processInfo.environment["FLOW_DATA_DIR"] == data)
        let executable = URL(fileURLWithPath: CommandLine.arguments[1])
        let first = TaskHistoryModel(executable: executable)
        first.list()
        try await wait { !first.busy }
        precondition(!first.settings.enabled && first.tasks.isEmpty && first.error == nil)
        first.configure(enabled: true, days: 7)
        try await wait { !first.busy }
        precondition(first.settings.enabled && !first.settings.rememberUndo)
        first.configure(rememberUndo: true)
        try await wait { !first.busy }
        precondition(first.settings.rememberUndo)
        let bridge = Bridge(executable: executable)
        // A failed planned request must never save its unchecked draft.
        // A watch still records an eligible search term through the same bridge.
        for planned in [true, false] {
            var response: DesktopEvent?
            var request: [String: Any] = [
                "op": planned ? "computer" : "watch", "pid": 42,
                "text": planned ? "Click hidden" : "Watch Blue",
                "controller": dir.appendingPathComponent("absent").path, "identity": "fixture"
            ]
            if planned {
                request["protocol"] = 2
                request["review_mode"] = "plan"
            }
            bridge.start(request) {
                response = $0
            }
            try await wait { response != nil }
            precondition(response?.event == .error)
        }
        let model = TaskHistoryModel(executable: executable)
        model.search = "blUe"
        model.list()
        try await wait { !model.busy }
        precondition(model.tasks.count == 1 && model.settings.days == 7 && model.settings.rememberUndo)
        let id = model.tasks[0].id
        model.detail(id)
        try await wait { !model.busy }
        precondition(model.selected?.draft == "Watch Blue" && model.timeline.last?.kind == "error")
        model.delete(id)
        try await wait { !model.busy }
        precondition(model.tasks.count == 1 && model.tasks[0].draft == nil && model.selected == nil)
        model.configure(enabled: false)
        try await wait { !model.busy }
        precondition(!model.settings.enabled && !model.settings.rememberUndo)
        model.clear()
        try await wait { !model.busy }
        precondition(model.tasks.isEmpty && model.error == nil)
    }
}
