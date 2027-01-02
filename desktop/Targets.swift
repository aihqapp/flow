import AppKit
import Combine

struct TargetApp: Identifiable, Equatable {
    let id: Int32
    let name: String
    fileprivate let application: NSRunningApplication?
    fileprivate let helper: Process?

    static let browser = TargetApp(id: -1, name: "Isolated browser", application: nil, helper: nil)
    static let previous = TargetApp(id: -2, name: "Previous action", application: nil, helper: nil)
    static let applications = TargetApp(id: -3, name: "Applications", application: nil, helper: nil)

    var isPractice: Bool { helper != nil }

    // Native activation accepts the bundle's actual name only. Never
    // interpolate list separators, paths or extra commands from a title.
    var activation: String? {
        guard let label = application?.bundleURL?.deletingPathExtension().lastPathComponent,
              label.range(of: #"^[\p{L}\p{N}][\p{L}\p{N} ._'()-]{0,127}$"#, options: .regularExpression) != nil,
              label.range(of: #"(?i)\b(?:and|then|open|start|activate|launch|switch|bring)\b"#,
                          options: .regularExpression) == nil else { return nil }
        return "Open " + label
    }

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

    // A nonactivating panel leaves the current application in front.
    func foreground() -> TargetApp? {
        guard let active = NSWorkspace.shared.frontmostApplication,
              active.processIdentifier != getpid(),
              let bound = apps.first(where: { $0.application == active || ($0.isPractice && $0.id == active.processIdentifier) }),
              isCurrent(bound) else { return nil }
        return bound
    }

    // Bind implicit speech to a live window at onset. An unknown window
    // must never become an unscoped request later.
    enum SpeechFocus: Equatable {
        case unavailable
        case window(TargetApp, UInt32)

        func confirmed(against current: SpeechFocus) -> (TargetApp, UInt32)? {
            guard case let .window(app, id) = self, id != 0, self == current else { return nil }
            return (app, id)
        }
    }

    func speechFocus() -> SpeechFocus {
        refresh()
        guard let app = foreground(), let window = windows(for: app).first,
              foreground() == app else { return .unavailable }
        return .window(app, window.id)
    }

    func isCurrent(_ app: TargetApp) -> Bool {
        if let helper = app.helper {
            return practiceApp == app && helper.isRunning
        }
        guard let current = NSRunningApplication(processIdentifier: app.id) else { return false }
        return current == app.application && !current.isTerminated && current.activationPolicy == .regular
    }

    // PID alone is not a binding. Mirror the controller's kernel timestamp
    // check, then keep NSRunningApplication's process identity for later tasks.
    func openedApplication(_ event: DesktopEvent) -> TargetApp? {
        guard let pid = event.application_pid, pid > 0, pid != getpid(),
              let path = event.application_path, let started = event.application_started,
              let app = NSRunningApplication(processIdentifier: pid),
              app.bundleURL?.resolvingSymlinksInPath().path == path else { return nil }
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.size)
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size,
              info.pbi_pid == UInt32(pid), info.pbi_start_tvsec > 0,
              info.pbi_start_tvusec < 1_000_000,
              info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec == started else { return nil }
        let target = TargetApp(id: pid, name: app.localizedName ?? "Application \(pid)",
                               application: app, helper: nil)
        return isCurrent(target) ? target : nil
    }

    // Ask Launch Services which app owns the capability. Never open a URL
    // or pass the user's words, contact information or arguments to a handler.
    static func suggestedHandler(for category: String) -> String? {
        let scheme: String
        switch category.lowercased() {
        case "call", "calls", "calling", "phone calls": scheme = "tel"
        case "email", "emails", "mail", "mails": scheme = "mailto"
        case "web browser", "browser": scheme = "https"
        case "calendar", "calendars": scheme = "webcal"
        case "messages", "text messages": scheme = "sms"
        default: return nil
        }
        guard let url = URL(string: scheme + ":"),
              let app = NSWorkspace.shared.urlForApplication(toOpen: url),
              app.pathExtension == "app" else { return nil }
        return app.deletingPathExtension().lastPathComponent
    }

    // This match only selects the restricted app-only decoder. It cannot
    // authorize a launch. Rust resolves the complete command before review.
    static func requestsApplications(_ goal: String) -> Bool {
        let pattern = #"(?i)^\s*(?:(?:can|could|would)\s+you\s+)?(?:please[,\s]+)?(?:open|launch|start|activate|switch\s+to|bring\s+up)\s+\S"#
        return goal.range(of: pattern, options: .regularExpression) != nil
    }

    // Only peel off one explicit launch followed by an action clause.
    // The application resolver still owns the name. Lists stay intact.
    static func launchThenAction(_ text: String) -> (launch: String, action: String)? {
        guard requestsApplications(text), let split = text.range(
            of: #"(?i)(?:,?\s+(?:and\s+(?:then\s+)?|then\s+)|[.,;]\s+)(?=(?:point|highlight|show|demonstrate|click|tap|press|scroll|check|read|select|draw|find|tell|turn|type|draft|wait|maximi[sz]e|clear|calculate|compute|evaluate|multiply|add|divide|subtract|drag|move)\s)"#,
            options: .regularExpression
        ) else { return nil }
        let launch = String(text[..<split.lowerBound])
        let action = String(text[split.upperBound...])
        guard launch.range(of: #"(?i),|\s(?:and|then)\s"#, options: .regularExpression) == nil,
              !action.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        return (launch, action)
    }

    private static func windowRequest(_ words: String) -> (name: String?, command: String)? {
        let words = words.replacingOccurrences(
            of: #"(?i)^(?:(?:can|could|would)\s+you\s+)?(?:please[,\s]+)?"#, with: "", options: .regularExpression)
        let parts = words.lowercased().trimmingCharacters(in: .punctuationCharacters)
            .split(whereSeparator: \.isWhitespace).map(String.init)
        guard let verb = parts.first else { return nil }
        var name = Array(parts.dropFirst())
        let command: String
        switch verb {
        case "maximize", "maximise":
            if name.last == "window" { name.removeLast() }
            command = "Maximize window"
        case "clear" where ["value", "values", "display", "entry"].contains(name.last):
            name.removeLast()
            command = "Clear value"
        default: return nil
        }
        if name.first == "the" { name.removeFirst() }
        let phrase = name.joined(separator: " ")
        return (["", "it", "this", "current", "this app", "current app"].contains(phrase) ? nil : phrase, command)
    }

    private static func candidates(_ phrase: String, running: [String]) -> [String] {
        let matches = running.filter { $0.lowercased().hasPrefix(phrase) }
        let exact = matches.filter { $0.lowercased() == phrase }
        return exact.isEmpty && phrase.count >= 3 ? matches : exact
    }

    // A qualifier can never broaden a request. An abbreviation must name one
    // running application and must match the resolved destination.
    static func windowCommand(_ words: String, app: String, running: [String]) -> String? {
        guard let (phrase, command) = windowRequest(words) else { return nil }
        guard let phrase else { return command }
        let candidates = candidates(phrase, running: running)
        return candidates.count == 1 && candidates[0] == app ? command : nil
    }

    enum Address {
        case named(TargetApp, String), missing, unspecified
    }

    // Only strip a clear address. A bare mention in "type Notes" could be
    // the text to enter, and must never silently change the target.
    func addressed(_ goal: String, includeWindowCommands: Bool = false) -> Address {
        if includeWindowCommands, let (name, command) = Self.windowRequest(goal), let name {
            let names = Self.candidates(name, running: apps.map(\.name))
            if names.count > 1 { return .missing }
            if let name = names.first, let app = apps.first(where: { $0.name == name }) {
                return .named(app, command)
            }
        }
        let pattern = #"(?i)^(?:in|inside|using)\s+(.+?)(?:[,:\u2014]\s*|\s+then\s+)(.+)$"#
        if let match = goal.range(of: pattern, options: .regularExpression) {
            let name = String(goal[match]).replacingOccurrences(of: pattern, with: "$1", options: .regularExpression)
            let command = String(goal[match]).replacingOccurrences(of: pattern, with: "$2", options: .regularExpression)
            let chosen = apps.filter { $0.name.caseInsensitiveCompare(name.trimmingCharacters(in: .whitespaces)) == .orderedSame }
            return chosen.count == 1 ? .named(chosen[0], command) : .missing
        }
        let prefix = goal.range(of: #"(?i)^(?:in|inside|using)\s+"#, options: .regularExpression)
        if let prefix {
            let rest = String(goal[prefix.upperBound...])
            let matches = apps.filter { rest.lowercased().hasPrefix($0.name.lowercased() + " ") }
            guard matches.count == 1 else { return .missing }
            return .named(matches[0], String(rest.dropFirst(matches[0].name.count + 1)))
        }
        return .unspecified
    }

    struct Window: Identifiable, Equatable {
        let id: UInt32
        let label: String
        let bounds: CGRect
    }

    // List geometry for the selected app only. Window titles can contain
    // personal information. The controller still verifies the chosen ID.
    func windows(for app: TargetApp) -> [Window] {
        guard isCurrent(app), let rows = CGWindowListCopyWindowInfo(
            [.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID
        ) as? [[String: Any]] else { return [] }
        return rows.compactMap { row in
            guard row[kCGWindowOwnerPID as String] as? Int32 == app.id,
                  row[kCGWindowLayer as String] as? Int == 0,
                  let id = row[kCGWindowNumber as String] as? UInt32, id != 0,
                  let box = row[kCGWindowBounds as String] as? [String: Any],
                  let bounds = CGRect(dictionaryRepresentation: box as CFDictionary),
                  bounds.width > 0, bounds.height > 0 else { return nil }
            return Window(id: id, label: "#\(id)   \(Int(bounds.width))×\(Int(bounds.height)) at \(Int(bounds.minX)), \(Int(bounds.minY))", bounds: bounds)
        }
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
