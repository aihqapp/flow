import AppKit
import ApplicationServices

// pin-chat.sh creates two bundles of this executable. Each owns one empty
// NSTextView. Closing the test process also closes both editors' input pipes.
@MainActor
private final class Editor: NSObject, NSApplicationDelegate {
    let window = NSWindow(contentRect: NSRect(x: 160, y: 120, width: 420, height: 170),
                          styleMask: [.titled, .closable], backing: .buffered, defer: false)

    func applicationDidFinishLaunching(_ notification: Notification) {
        DispatchQueue.global().async {
            _ = FileHandle.standardInput.readDataToEndOfFile()
            exit(0)
        }
        let field = NSTextView(frame: window.contentView!.bounds)
        field.isRichText = false
        window.title = "Pin test · " + ProcessInfo.processInfo.processName
        window.contentView = field
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(field)
        NSApp.activate()
    }
}

@main
@MainActor
struct PinChatTest {
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ message: String) { description = message }
    }

    static func main() {
        if CommandLine.arguments.contains("--editor") {
            let app = NSApplication.shared
            app.setActivationPolicy(.regular)
            let editor = Editor()
            app.delegate = editor
            withExtendedLifetime(editor) { app.run() }
            return
        }
        do {
            guard AXIsProcessTrusted() else { throw Failure("The test terminal needs Accessibility access.") }
            try exercise(URL(fileURLWithPath: CommandLine.arguments[1]), CommandLine.arguments[2])
        } catch {
            FileHandle.standardError.write(Data("Pin test failed: \(error)\n".utf8))
            exit(1)
        }
    }

    static func pause(_ seconds: Double) {
        RunLoop.current.run(until: Date().addingTimeInterval(seconds))
    }

    static func wait(_ reason: String, _ ready: () -> Bool) throws {
        for _ in 0..<160 {
            if ready() { return }
            pause(0.05)
        }
        throw Failure(reason)
    }

    static func read(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        AXUIElementCopyAttributeValue(element, name as CFString, &value)
        return value
    }

    static func child(_ element: AXUIElement, _ name: String) -> AXUIElement? {
        guard let value = read(element, name), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return (value as! AXUIElement)
    }

    static func value(_ field: AXUIElement) -> String? {
        (read(field, "AXValue") as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    static func exercise(_ root: URL, _ mode: String) throws {
        var jobs: [Process] = []
        defer {
            DictationPin.shared.clear()
            for job in jobs.reversed() where job.isRunning {
                job.terminate()
                job.waitUntilExit()
            }
        }
        func launch(_ name: String) throws -> NSRunningApplication {
            let process = Process()
            if name == "Chat" && mode == "chrome" {
                process.executableURL = URL(fileURLWithPath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
                process.arguments = [
                    "--user-data-dir=" + root.appendingPathComponent("profile").path,
                    "--no-first-run", "--no-default-browser-check", "--disable-sync",
                    "--disable-background-networking", "--disable-extensions", "--disable-popup-blocking",
                    "--app=" + root.appendingPathComponent("chat.html").absoluteString,
                ]
            } else {
                process.executableURL = root.appendingPathComponent("\(name).app/Contents/MacOS/\(name)")
                process.arguments = ["--editor"]
            }
            process.standardInput = Pipe()
            try process.run()
            jobs.append(process)
            let pid = process.processIdentifier
            let ax = AXUIElementCreateApplication(pid)
            try wait("\(name) fixture window") {
                process.isRunning && child(ax, "AXFocusedWindow") != nil
            }
            guard let app = NSRunningApplication(processIdentifier: pid) else { throw Failure(name) }
            return app
        }
        let other = try launch("Other")
        let chat = try launch("Chat")
        func active(_ app: NSRunningApplication) -> Bool {
            !app.isTerminated && NSWorkspace.shared.frontmostApplication?.processIdentifier == app.processIdentifier
        }
        func focus(_ app: NSRunningApplication) throws -> AXUIElement {
            let ax = AXUIElementCreateApplication(app.processIdentifier)
            app.activate()
            try wait("\(mode) editor focus") {
                guard active(app), let field = child(ax, "AXFocusedUIElement"),
                      let role = read(field, "AXRole") as? String else { return false }
                return ["AXTextArea", "AXTextField"].contains(role) && value(field) == ""
            }
            guard let field = child(ax, "AXFocusedUIElement") else { throw Failure("Missing field") }
            var pid: pid_t = 0
            guard AXUIElementGetPid(field, &pid) == .success, pid == app.processIdentifier else {
                throw Failure("Unexpected editor owner")
            }
            return field
        }
        chat.activate()
        try wait("Active chat") { active(chat) }
        // Flow must request the web editor tree itself on an ordinary
        // browser launch. Let Chrome finish loading the local fixture.
        pause(mode == "chrome" ? 0.9 : 0.2)
        flowPinBegin(true)
        pause(0.4)
        let editor = try focus(chat)
        guard active(chat), flowPinRecording() != 0 else { throw Failure("Chat lost focus") }
        flowPinFromBar(flowPinRecording())
        guard !flowPinRefused(), flowPinToken() != 0 else { throw Failure("\(mode) pin refused") }
        guard let label = DictationPin.shared.displayName, label.contains("Pin test") else {
            throw Failure("Pin is missing its original window title")
        }
        var untouched: AXUIElement?
        if mode == "native" { untouched = try focus(other) }
        let token = flowPinFinish()
        guard token == flowPinToken(), token != .max, token != 0 else { throw Failure("Pin lost on release") }

        func insert(_ text: String) -> Bool {
            Array(text.utf8).withUnsafeBufferPointer { flowPinInsert(token, $0.baseAddress!, $0.count) }
        }
        func phrase(_ id: UInt64, _ text: String) -> Bool {
            Array(text.utf8).withUnsafeBufferPointer { flowContinuousInsert(id, $0.baseAddress!, $0.count) }
        }
        // Chrome can drop a trailing space on a background write. Confirm
        // the visible text and the return value, then continue that draft.
        let turns = mode == "chrome"
            ? [("first", "first"), (" second ", "first second"), (" third", "first second third")]
            : [("first", "first"), (" second", "first second")]
        for (index, (words, expected)) in turns.enumerated() {
            if index > 0 {
                if untouched == nil { untouched = try focus(other) }
                flowPinBegin(true)
                pause(0.2)
                guard flowPinFinish() == token else { throw Failure("Pin lost on next recording") }
            }
            let front = untouched == nil ? chat : other
            guard active(front) else { throw Failure("Unexpected foreground app before insert") }
            let confirmed = insert(words)
            try wait("\(mode) pinned editor did not receive turn \(index + 1) exactly once") { value(editor) == expected }
            guard confirmed else { throw Failure("\(mode) turn \(index + 1) arrived but was reported as failed") }
            guard active(front), (untouched.map { value($0) == "" } ?? true) else { throw Failure("Wrong foreground app or text") }
        }
        if mode == "native", let untouched {
            flowPinBegin(true, true)
            let pinned = flowContinuousBegin(flowPinRecording())
            guard pinned != 0, !flowContinuousUnpinned(pinned), active(other), phrase(pinned, "third"), phrase(pinned, "fourth"),
                  flowPinFinish() == token, phrase(pinned, "tail."),
                  value(editor) == "first second third fourth tail.", active(other), value(untouched) == "" else {
                throw Failure("Pinned continuous phrases including the final tail must land once without focus theft")
            }
            flowPinToggle()
            guard !phrase(pinned, "stale") else { throw Failure("Unpin must invalidate late phrases") }
            flowContinuousEnd(pinned)

            // Cancel immediately, while the editor fingerprint may still be in flight.
            flowPinBegin(false, true)
            let cancelled = flowContinuousBegin(flowPinRecording())
            guard cancelled != 0, flowContinuousUnpinned(cancelled) else { throw Failure("Missing recording") }
            flowContinuousEnd(cancelled)
            pause(0.2)
            guard !flowContinuousUnpinned(cancelled), !phrase(cancelled, "cancelled"), value(untouched) == "" else {
                throw Failure("Cancellation allowed a late write")
            }
            _ = flowPinFinish()

            // A short recording can finish before the first phrase settles.
            // The initial editor must still be available with the bar hidden.
            flowPinBegin(false, true)
            let late = flowPinRecording()
            pause(0.2)
            guard flowPinFinish() == 0, flowContinuousBegin(late) == late,
                  phrase(late, "first"), phrase(late, "second"), value(untouched) == "first second" else {
                throw Failure("Unpinned phrases did not land in the original editor")
            }
            flowContinuousEnd(late)
            guard !phrase(late, "repeat") else { throw Failure("A finished session accepted another phrase") }

            flowPinBegin(true, true)
            let moved = flowContinuousBegin(flowPinRecording())
            pause(0.2)
            chat.activate()
            try wait("Change of focus") { active(chat) }
            guard moved != 0, !phrase(moved, "wrong window"), active(chat),
                  value(untouched) == "first second", value(editor) == "first second third fourth tail." else {
                throw Failure("A focus change must suspend unpinned insertion")
            }
            _ = flowPinFinish()

            flowPinBegin(true, true)
            let recording = flowPinRecording()
            let during = flowContinuousBegin(recording)
            pause(0.2)
            flowPinFromBar(recording)
            other.activate()
            try wait("Pinned window in background") { active(other) }
            guard during != 0, !phrase(moved, "retry"), phrase(during, "Next."),
                  value(editor) == "first second third fourth tail. Next.", active(other) else {
                throw Failure("A Pin on the recording bar must address that session's original editor")
            }
            var cursor = CFRange(location: 0, length: 0)
            guard let position = AXValueCreate(.cfRange, &cursor),
                  AXUIElementSetAttributeValue(editor, "AXSelectedTextRange" as CFString, position) == .success,
                  !phrase(during, "wrong caret"), value(editor) == "first second third fourth tail. Next." else {
                throw Failure("Moved caret accepted a continuation")
            }
            _ = flowPinFinish()
            flowContinuousEnd(during)

            // Replacing content while restoring the same caret is still a user edit.
            flowPinBegin(true, true)
            let edited = flowContinuousBegin(flowPinRecording())
            pause(0.2)
            let replacement = "First second third fourth tail. Next."
            guard edited != 0,
                  AXUIElementSetAttributeValue(editor, "AXValue" as CFString, replacement as CFString) == .success,
                  AXUIElementSetAttributeValue(editor, "AXSelectedTextRange" as CFString, position) == .success,
                  !phrase(edited, "wrong content"), value(editor) == replacement, active(other) else {
                throw Failure("A manually edited draft accepted a continuation")
            }
            _ = flowPinFinish()
            flowContinuousEnd(edited)
            print("Continuous dictation preserved the pinned editor, refused focus, caret and draft changes, and flushed only the tail.")
        }
        if mode == "chrome" {
            let ax = AXUIElementCreateApplication(chat.processIdentifier)
            guard let original = child(editor, "AXWindow") else { throw Failure("Lost pinned window") }
            // Reactivating Chrome opens the fixture's second window in the same process.
            chat.activate()
            try wait("Second Chrome editor") {
                guard active(chat), let window = child(ax, "AXFocusedWindow"), !CFEqual(window, original),
                      let field = child(ax, "AXFocusedUIElement") else { return false }
                return (read(window, "AXTitle") as? String)?.contains("Pin other window") == true
                    && value(field) == "untouched"
            }
            guard let popup = child(ax, "AXFocusedWindow"), let second = child(ax, "AXFocusedUIElement") else {
                throw Failure("Lost second Chrome editor")
            }
            func popupUnchanged() -> Bool {
                guard active(chat), let window = child(ax, "AXFocusedWindow"),
                      let field = child(ax, "AXFocusedUIElement") else { return false }
                return CFEqual(window, popup) && CFEqual(field, second) && value(second) == "untouched"
            }
            flowPinBegin(true, true)
            let sequence = flowContinuousBegin(flowPinRecording())
            defer { flowContinuousEnd(sequence) }
            pause(0.2)
            guard sequence != 0, popupUnchanged(), phrase(sequence, "fourth") else {
                throw Failure("Pin failed after switching Chrome windows")
            }
            let expected = "first second third fourth"
            try wait("Fourth turn did not land exactly once in the pinned window") { value(editor) == expected }
            guard popupUnchanged() else { throw Failure("Pin changed the second Chrome window or focus") }
            try wait("Same-document chat switch") {
                (read(original, "AXTitle") as? String)?.contains("Switched conversation") == true
            }
            pause(0.2)
            guard flowPinFinish() == token, !phrase(sequence, "wrong chat"),
                  !insert("wrong chat"), value(editor) == expected, popupUnchanged() else {
                throw Failure("A changed address reused the original composer")
            }
            try wait("Second chat navigation") {
                (read(original, "AXTitle") as? String)?.contains("Pin second chat") == true
            }
            guard let untouched, !insert("stale"), popupUnchanged(), value(untouched) == "",
                  DictationPin.shared.displayName == label else {
                throw Failure("Stale pin was reused after navigation")
            }
        }
        print("Pin \(mode) passed. All turns went to the original editor without stealing focus.")
    }
}
