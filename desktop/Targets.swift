import AppKit
import Combine

struct TargetApp: Identifiable, Equatable {
    let id: Int32
    let name: String
    fileprivate let application: NSRunningApplication?
    fileprivate let helper: Process?

    static let browser = TargetApp(id: -1, name: "Isolated browser", application: nil, helper: nil)
    static let previous = TargetApp(id: -2, name: "Previous action", application: nil, helper: nil)

    var isPractice: Bool { helper != nil }

    // NSRunningApplication equality distinguishes launches even when a PID is reused.
    static func == (lhs: TargetApp, rhs: TargetApp) -> Bool {
        lhs.id == rhs.id && lhs.application == rhs.application && lhs.helper === rhs.helper
    }

}

@MainActor
final class Targets: ObservableObject {
    @Published private(set) var apps: [TargetApp] = []
    private var practiceApp: TargetApp?

    private let practiceExecutable: URL
    private let runningApps: () -> [NSRunningApplication]

    init(practiceExecutable: URL = Bundle.main.bundleURL.appending(path: "Contents/Helpers/Flow Practice.app/Contents/MacOS/FlowPractice"),
         runningApps: @escaping () -> [NSRunningApplication] = { NSWorkspace.shared.runningApplications }) {
        self.practiceExecutable = practiceExecutable
        self.runningApps = runningApps
    }

    func refresh() {
        var list = runningApps().compactMap { app -> TargetApp? in
            let pid = app.processIdentifier
            guard app.activationPolicy == .regular, !app.isTerminated, pid > 0,
                  pid != getpid(), pid != practiceApp?.id else { return nil }
            return TargetApp(id: pid, name: app.localizedName ?? "Application \(pid)",
                             application: app, helper: nil)
        }
        list.sort { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        if let practiceApp, isCurrent(practiceApp) {
            list.insert(practiceApp, at: 0)
        }
        apps = list
    }

    func isCurrent(_ app: TargetApp) -> Bool {
        if let helper = app.helper {
            return practiceApp == app && helper.isRunning
        }
        guard let current = NSRunningApplication(processIdentifier: app.id) else { return false }
        return current == app.application && !current.isTerminated && current.activationPolicy == .regular
    }

    func practice() throws -> TargetApp {
        if let practiceApp, isCurrent(practiceApp) { return practiceApp }

        let helper = Process()
        helper.executableURL = practiceExecutable
        helper.standardInput = Pipe()
        helper.terminationHandler = { [weak self] process in
            DispatchQueue.main.async {
                guard self?.practiceApp?.helper === process else { return }
                self?.practiceApp = nil
                self?.refresh()
            }
        }
        try helper.run()
        let app = TargetApp(id: helper.processIdentifier, name: "Flow Practice",
                            application: nil, helper: helper)
        practiceApp = app
        refresh()
        return app
    }

    func stopPractice() {
        guard let helper = practiceApp?.helper else { return }
        practiceApp = nil
        if helper.isRunning { helper.terminate() }
        apps.removeAll { $0.isPractice }
    }
}
