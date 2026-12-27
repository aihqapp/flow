import AppKit
import ApplicationServices

// The disposable desktop is launched by live-engine.sh. Locate it by PID,
// never through the user's active window or by bundle identifier alone.
@main
struct LivePanes {
    static func read(_ item: AXUIElement, _ key: String) -> CFTypeRef? {
        var value: CFTypeRef?
        AXUIElementCopyAttributeValue(item, key as CFString, &value)
        return value
    }

    static func find(_ item: AXUIElement, role: String, containing label: String, depth: Int = 0) -> AXUIElement? {
        if (read(item, "AXRole") as? String) == role {
            for key in ["AXTitle", "AXDescription", "AXValue", "AXIdentifier"] {
                if let text = read(item, key) as? String, text.contains(label) { return item }
            }
        }
        guard depth < 32 else { return nil }
        for child in read(item, "AXChildren") as? [AXUIElement] ?? [] {
            if let match = find(child, role: role, containing: label, depth: depth + 1) { return match }
        }
        return nil
    }

    static func wait(_ description: String, _ check: () -> AXUIElement?) -> AXUIElement {
        for _ in 0..<120 {
            if let item = check() { return item }
            RunLoop.current.run(until: Date().addingTimeInterval(0.1))
        }
        FileHandle.standardError.write(Data("Unavailable in Flow window: \(description)\n".utf8))
        exit(1)
    }

    static func main() {
        guard let pid = Int32(CommandLine.arguments[1]),
              NSRunningApplication(processIdentifier: pid)?.bundleIdentifier == "app.aihq.flow.voice" else { exit(2) }
        if CommandLine.arguments.contains("--setup") {
            let target = NSRunningApplication(processIdentifier: pid)
            target?.activate(options: [.activateAllWindows])
            RunLoop.current.run(until: Date().addingTimeInterval(0.45))
        }
        let app = AXUIElementCreateApplication(pid)
        func windows() -> [AXUIElement] {
            (read(app, "AXWindows") as? [AXUIElement] ?? []).filter { read($0, "AXSubrole") as? String == "AXStandardWindow" }
        }
        let window = wait("Flow Voice") { windows().first }
        func press(_ role: String, _ label: String) {
            let item = wait(label) {
                guard let control = find(window, role: role, containing: label),
                      read(control, "AXEnabled") as? Bool != false else { return nil }
                return control
            }
            if AXUIElementPerformAction(item, "AXPress" as CFString) != .success { exit(3) }
        }
        func pane(_ label: String, _ role: String, _ control: String) {
            press("AXGroup", label)
            _ = wait(label + " → " + control) { find(window, role: role, containing: control) }
            let visible = windows()
            if visible.count != 1 || !CFEqual(window, visible[0]) { exit(4) }
            print("One window · " + label)
        }
        if CommandLine.arguments.contains("--setup") {
            // Opt-in check on an already linked installation. Never grant
            // permissions, start authentication or change a Lab.
            press("AXButton", "Settings sync with Google")
            func sheet(_ role: String, _ text: String) -> AXUIElement {
                wait(text) { find(app, role: role, containing: text) }
            }
            _ = sheet("AXButton", "Done")
            _ = sheet("AXStaticText", "Finish setting up this Mac")
            let check = sheet("AXButton", "Check again")
            if AXUIElementPerformAction(check, "AXPress" as CFString) != .success { exit(9) }
            for item in ["Microphone", "Accessibility", "Speech model", "Local OCR",
                         "Keep Recordings", "Ask project", "Computer Use", "Meetings"] {
                _ = sheet("AXStaticText", item)
            }
            if CommandLine.arguments.count == 4 {
                let key = CommandLine.arguments[3]
                let action = sheet("AXButton", "setup-" + key)
                guard AXUIElementPerformAction(action, "AXPress" as CFString) == .success else { exit(11) }
                _ = wait("Checklist dismissed") {
                    find(app, role: "AXStaticText", containing: "Finish setting up this Mac") == nil ? window : nil
                }
                switch key {
                case "ask":
                    _ = wait(key) { find(window, role: "AXButton", containing: "Conversations") }
                case "computer":
                    _ = wait(key) { find(window, role: "AXButton", containing: "Task tools") }
                case "labs.local_ocr", "labs.keep_recordings":
                    _ = wait(key) { find(window, role: "AXButton", containing: "Hex on GitHub") }
                case "meetings":
                    _ = wait(key) { find(window, role: "AXButton", containing: "Turn on Meetings") }
                case "model":
                    _ = wait(key) { find(window, role: "AXButton", containing: "choose-model") }
                default: exit(12)
                }
                guard windows().count == 1 else { exit(13) }
                print("Checklist opened " + key + " in Flow Voice")
                return
            }
            let done = sheet("AXButton", "Done")
            if AXUIElementPerformAction(done, "AXPress" as CFString) != .success { exit(10) }
            print("Linked Google setup sheet, refresh and Done passed")
            return
        }
        pane("Ask", "AXButton", "Conversations")
        pane("Computer Use", "AXButton", "Task tools")
        press("AXRadioButton", "Browser")
        pane("Writing styles", "AXHeading", "Writing styles")
        pane("Transforms", "AXButton", "Jira draft")
        let source = wait("Transform input") { find(window, role: "AXTextArea", containing: "Enter text") }
        let sample = "Fix voice input\nReproduce on Mac\nAdd a regression test"
        guard AXUIElementSetAttributeValue(source, "AXValue" as CFString, sample as CFString) == .success else { exit(5) }
        press("AXButton", "Jira draft")
        _ = wait("Jira draft preview") {
            find(window, role: "AXStaticText", containing: "Summary: Fix voice input\n\nDescription:\nReproduce on Mac\n• Add a regression test")
        }
        press("AXButton", "Custom prompt")
        func setText(_ label: String, _ text: String) {
            let field = wait(label) { find(window, role: "AXTextArea", containing: label) }
            guard AXUIElementSetAttributeValue(field, "AXValue" as CFString, text as CFString) == .success else { exit(6) }
            _ = wait("Applied edit") { find(window, role: "AXTextArea", containing: text) }
        }
        setText("Prompt name", "Make brief")
        setText("Rewrite instructions", "Summarize this draft")
        press("AXButton", "Save prompt")
        _ = wait("Saved prompt") { find(window, role: "AXButton", containing: "Make brief") }
        press("AXButton", "Preview with Codex")
        _ = wait("Rewrite preview") { find(window, role: "AXStaticText", containing: "Reviewed fixture preview") }
        press("AXButton", "Clear")
        pane("Scratchpad", "AXButton", "New draft")
        setText("Type or dictate", "First saved draft")
        press("AXButton", "New draft")
        setText("Type or dictate", "Second saved draft")
        press("AXButton", "First saved draft")
        _ = wait("Restored draft") { find(window, role: "AXTextArea", containing: "First saved draft") }
        press("AXButton", "Open in Transforms")
        _ = wait("Transferred draft") { find(window, role: "AXTextArea", containing: "First saved draft") }
        press("AXButton", "Clear")
        pane("History", "AXHeading", "History")
        pane("Labs", "AXButton", "Hex on GitHub")
        _ = wait("Labs credit") { find(window, role: "AXStaticText", containing: "experiments come from Hex") }
        pane("What's new", "AXButton", "Hex on GitHub")
        _ = wait("Release credit") { find(window, role: "AXStaticText", containing: "highlights come from Hex") }
        pane("Ask", "AXButton", "Conversations")
        pane("General", "AXHeading", "General")
        press("AXButton", "Settings sync with Google")
        let signIn = wait("Google sign-in sheet") { find(app, role: "AXButton", containing: "Sign in with Google") }
        guard read(signIn, "AXEnabled") as? Bool == false else { exit(7) }
        let done = wait("Dismiss without signing in") { find(app, role: "AXButton", containing: "Done") }
        if AXUIElementPerformAction(done, "AXPress" as CFString) != .success { exit(8) }
        print("Google sync sheet stayed offline without a client")
    }
}
