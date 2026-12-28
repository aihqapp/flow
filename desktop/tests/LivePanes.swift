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
            if label.isEmpty { return item }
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
            for id in ["flow-appearance", "flow-notifications", "flow-settings-backup"] {
                _ = wait(label + " → " + id) { find(window, role: "AXButton", containing: id) }
            }
            let visible = windows()
            if visible.count != 1 || !CFEqual(window, visible[0]) { exit(4) }
            print("One window · " + label)
        }
        if CommandLine.arguments.contains("--setup") {
            // Opt-in check on an already linked installation. Never grant
            // permissions, start authentication or change a Lab.
            if CommandLine.arguments.contains("--verify-sync") {
                pane("General", "AXHeading", "General")
            }
            press("AXButton", "flow-settings-backup")
            func sheet(_ role: String, _ text: String) -> AXUIElement {
                wait(text) { find(app, role: role, containing: text) }
            }
            if CommandLine.arguments.contains("--verify-sync") {
                // No account name, settings, prompt text or dictations in the result.
                let done = sheet("AXButton", "Done")
                _ = sheet("AXStaticText", "Last synced")
                if let imported = ProcessInfo.processInfo.environment["FLOW_VERIFY_IMPORTED_WORDS"] {
                    _ = sheet("AXStaticText", imported + " words from old Flow")
                    if CommandLine.arguments.contains("--repeat") {
                        // Require a new successful exchange, even if the prior
                        // receipt is still visible while a request is in flight.
                        func timestamp(_ item: AXUIElement) -> String? {
                            ["AXValue", "AXDescription", "AXTitle"].compactMap {
                                read(item, $0) as? String
                            }.first { $0.contains("Last synced") }
                        }
                        guard let before = timestamp(sheet("AXStaticText", "Last synced")) else { exit(10) }
                        RunLoop.current.run(until: Date().addingTimeInterval(1.1))
                        let action = sheet("AXButton", "Sync now")
                        guard AXUIElementPerformAction(action, "AXPress" as CFString) == .success else { exit(10) }
                        _ = wait("New Google Sync receipt") {
                            guard let label = find(app, role: "AXStaticText", containing: "Last synced"),
                                  let current = timestamp(label), current != before else { return nil }
                            return find(app, role: "AXStaticText", containing: imported + " words from old Flow")
                        }
                        print("A second Google Sync completed with the same imported count.")
                    }
                }
                guard AXUIElementPerformAction(done, "AXPress" as CFString) == .success else { exit(10) }
                pane("Home", "AXButton", "View History")
                if let expected = ProcessInfo.processInfo.environment["FLOW_VERIFY_HOME_WORDS"] {
                    _ = wait("Lifetime words") { find(window, role: "AXStaticText", containing: expected) }
                }
                print("Google Drive sync completed since launch.")
                return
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
        pane("Home", "AXButton", "View History")
        let dark = find(window, role: "AXButton", containing: "Switch to light mode") != nil
        press("AXButton", "flow-appearance")
        let switched = dark ? "Switch to dark mode" : "Switch to light mode"
        _ = wait(switched) { find(window, role: "AXButton", containing: switched) }
        if CommandLine.arguments.contains("--accuracy") {
            let env = ProcessInfo.processInfo.environment
            guard let fixture = env["HEX_AUDIO_FIXTURE"], let profile = env["FLOW_ENGINE_DIR"],
                  let target = NSRunningApplication(processIdentifier: pid),
                  let executable = target.executableURL,
                  executable.deletingLastPathComponent().path.hasSuffix("/Flow Voice.app/Contents/MacOS"),
                  fixture == URL(fileURLWithPath: profile).deletingLastPathComponent()
                    .appendingPathComponent("voice.wav").path,
                  FileManager.default.fileExists(atPath: fixture) else { exit(14) }
            target.activate(options: [.activateAllWindows])
            RunLoop.current.run(until: Date().addingTimeInterval(0.45))
            guard find(window, role: "AXButton", containing: "Measure") == nil else { exit(15) }
            pane("Labs", "AXButton", "Start reading test")
            press("AXButton", "Start reading test")
            _ = wait("Voice accuracy sheet") { find(app, role: "AXStaticText", containing: "Sentence 1 of 5") }
            func choose(_ title: String) {
                let button = wait(title) { find(app, role: "AXButton", containing: title) }
                guard AXUIElementPerformAction(button, "AXPress" as CFString) == .success else { exit(15) }
            }
            for n in 1...5 {
                choose("Record")
                _ = wait("Listening") { find(app, role: "AXButton", containing: "Stop") }
                RunLoop.current.run(until: Date().addingTimeInterval(2.4))
                choose("Stop")
                choose(n == 5 ? "Save score" : "Next sentence")
            }
            choose("Done")
            press("AXButton", "Start reading test")
            _ = wait("Saved score") { find(app, role: "AXStaticText", containing: "Previous reading") }
            choose("Cancel")
            print("The Labs reading test completed five synthetic readings and restored its score.")
        }
        pane("Ask", "AXButton", "Conversations")
        let chats = wait("Conversation list") { find(window, role: "AXButton", containing: "Conversations") }
        let label = (read(chats, "AXDescription") as? String) ?? (read(chats, "AXTitle") as? String)
        guard label == "Conversations" else { fatalError("Conversations should be announced once") }
        _ = wait("Ask voice chat") { find(window, role: "AXButton", containing: "Voice chat") }
        _ = wait("Ask microphone") { find(window, role: "AXButton", containing: "Dictate a question") }
        _ = wait("Appearance follows the pane") { find(window, role: "AXButton", containing: switched) }
        press("AXButton", "flow-appearance")
        _ = wait("Restored theme") {
            find(window, role: "AXButton", containing: dark ? "Switch to light mode" : "Switch to dark mode")
        }
        pane("Computer Use", "AXButton", "Task tools")
        press("AXRadioButton", "Browser")
        pane("Writing styles", "AXHeading", "Writing styles")
        press("AXRadioButton", "Notes")
        pane("Output", "AXHeading", "Output")
        press("AXButton", "Advanced")
        _ = wait("Optional setup") { find(window, role: "AXButton", containing: "Copy setup instructions") }
        pane("Transforms", "AXRadioButton", "Jira draft")
        let source = wait("Transform input") { find(window, role: "AXTextArea", containing: "Enter text") }
        let sample = "Fix voice input\nReproduce on Mac\nAdd a regression test"
        guard AXUIElementSetAttributeValue(source, "AXValue" as CFString, sample as CFString) == .success else { exit(5) }
        press("AXRadioButton", "Jira draft")
        _ = wait("Jira draft preview") {
            find(window, role: "AXStaticText", containing: "Summary: Fix voice input\n\nDescription:\nReproduce on Mac\n• Add a regression test")
        }
        press("AXRadioButton", "Draft with Codex")
        press("AXButton", "Preview with Codex")
        _ = wait("Jira prompt preview") {
            find(window, role: "AXStaticText", containing: "Reviewed ticket draft")
        }
        press("AXRadioButton", "Custom prompt")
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
        // Sheets need an active AppKit parent, even for an AX press.
        NSRunningApplication(processIdentifier: pid)?.activate(options: [.activateAllWindows])
        RunLoop.current.run(until: Date().addingTimeInterval(0.45))
        _ = wait("General shows the current CLI") { find(window, role: "AXButton", containing: "Codex · CLI default") }
        press("AXButton", "AI provider")
        for id in ["codex", "claude", "opencode", "kiro-cli", "kimi", "agy"] {
            _ = wait("AI provider " + id) { find(app, role: "AXButton", containing: "provider-" + id) }
        }
        let refresh = wait("Kiro model discovery") { find(app, role: "AXButton", containing: "refresh-kiro-cli") }
        guard AXUIElementPerformAction(refresh, "AXPress" as CFString) == .success else { exit(16) }
        _ = wait("Refresh feedback") { find(app, role: "AXStaticText", containing: "1 model listed") }
        let kiro = wait("Kiro fixture installed") { find(app, role: "AXButton", containing: "provider-kiro-cli") }
        guard AXUIElementPerformAction(kiro, "AXPress" as CFString) == .success else { exit(16) }
        _ = wait("Selection feedback") { find(app, role: "AXStaticText", containing: "Kiro CLI is now your default") }
        let dismissPicker = wait("Save and dismiss AI provider") {
            guard let done = find(app, role: "AXButton", containing: "Done"),
                  read(done, "AXEnabled") as? Bool == true else { return nil }
            return done
        }
        guard AXUIElementPerformAction(dismissPicker, "AXPress" as CFString) == .success else { exit(16) }
        _ = wait("AI provider dismissed") {
            find(app, role: "AXStaticText", containing: "Default AI provider") == nil ? window : nil
        }
        _ = wait("General shows the new CLI") { find(window, role: "AXButton", containing: "Kiro CLI · CLI default") }
        pane("Transforms", "AXRadioButton", "Jira draft")
        setText("Enter text", sample)
        press("AXRadioButton", "Jira draft")
        press("AXRadioButton", "Draft with Kiro CLI")
        press("AXButton", "Preview with Kiro CLI")
        _ = wait("Kiro fixture response") { find(window, role: "AXStaticText", containing: "Kiro fixture draft") }
        press("AXButton", "Clear")
        print("Switching the default changed the Jira preview label and executable.")
        press("AXButton", "flow-settings-backup")
        let sheet = wait("Google sheet over Transforms") { find(app, role: "AXSheet", containing: "") }
        let signIn = wait("Google sign-in sheet") { find(sheet, role: "AXButton", containing: "Sign in with Google") }
        guard read(signIn, "AXEnabled") as? Bool == false else { exit(7) }
        let done = wait("Dismiss without signing in") { find(sheet, role: "AXButton", containing: "Done") }
        if AXUIElementPerformAction(done, "AXPress" as CFString) != .success { exit(8) }
        print("Google sync sheet stayed offline without a client")
    }
}
