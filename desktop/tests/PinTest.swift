import AppKit
import ApplicationServices

// Opt-in. Use only the owned Practice and input fixture windows.
@main
struct PinTest {
    @MainActor static func main() throws {
        let fixture = Process()
        fixture.executableURL = URL(fileURLWithPath: CommandLine.arguments[1])
        fixture.standardInput = Pipe()
        try fixture.run()
        defer { if fixture.isRunning { fixture.terminate() } }
        let pid = fixture.processIdentifier
        let app = AXUIElementCreateApplication(pid)
        let pin = DictationPin()
        var field: AXUIElement?
        for _ in 0..<60 {
            if let windows = read(app, "AXWindows") as? [AXUIElement], let window = windows.first,
               let views = read(window, "AXChildren") as? [AXUIElement],
               let editor = views.compactMap(findEditor).first {
                field = editor
                break
            }
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        }
        guard let field, let practice = NSRunningApplication(processIdentifier: pid) else {
            fatalError("Practice needs an accessible text field")
        }
        practice.activate()
        AXUIElementSetAttributeValue(field, "AXFocused" as CFString, kCFBooleanTrue)
        RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        // The HUD chooses the original editor during a take. Its first
        // transcript and the next one must be addressed to the same field.
        func begin() -> UInt64 {
            flowPinBegin(true)
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
            return flowPinRecording()
        }
        let first = begin()
        flowPinFromBar(first)
        let captured = flowPinFinish()
        precondition(captured != 0 && captured == flowPinToken() && !flowPinRefused())
        precondition(DictationPin.shared.insert("bar", token: captured))
        precondition(read(field, "AXValue") as? String == "bar")
        let second = begin()
        precondition(second != first && !DictationPin.shared.toggleRecording(first))
        precondition(flowPinFinish() == captured)
        let third = begin()
        flowPinFromBar(third)
        precondition(flowPinFinish() == 0 && flowPinToken() == 0)
        precondition(!DictationPin.shared.insert("stale", token: captured))
        precondition(AXUIElementSetAttributeValue(field, "AXValue" as CFString, "" as CFString) == .success)
        print("Recording bar pinned the current and following turns. Stale click and stale insertion refused.")
        // Sidebar and menu Unpin use the same bridge. Before stop, return
        // to ordinary dictation (including Labs › Return to app). A job
        // frozen at stop cannot be redirected by a later unpin.
        precondition(DictationPin.shared.capture(practice))
        _ = begin()
        flowPinToggle()
        precondition(flowPinFinish() == 0 && flowPinToken() == 0)
        precondition(DictationPin.shared.capture(practice))
        _ = begin()
        let frozen = flowPinFinish()
        precondition(frozen != 0 && frozen == flowPinToken())
        flowPinToggle()
        precondition(!DictationPin.shared.insert("stale", token: frozen))
        precondition(read(field, "AXValue") as? String == "")
        print("Menu Unpin restored ordinary routing only before stop. Frozen insert refused.")
        precondition(pin.capture(practice))
        let original = pin.token
        precondition(original != 0)
        precondition(pin.insert("pinned text", token: original))
        precondition(read(field, "AXValue") as? String == "pinned text")
        pin.clear()
        precondition(!pin.insert("stale", token: original))
        precondition(pin.capture(practice))
        precondition(!pin.insert("stale", token: original))
        precondition(read(field, "AXValue") as? String == "pinned text")
        let current = pin.token
        let transform = DictationPin()
        func select(_ location: Int, _ length: Int) {
            var range = CFRange(location: location, length: length)
            let value = AXValueCreate(.cfRange, &range)!
            precondition(AXUIElementSetAttributeValue(field, "AXSelectedTextRange" as CFString, value) == .success)
        }
        select(0, 6)
        let blocked = begin()
        precondition(!DictationPin.shared.toggleRecording(blocked))
        precondition(flowPinRefused() && flowPinFinish() == .max && flowPinToken() == 0)
        precondition(!pin.insert("ignore", token: current))
        precondition(transform.capture(practice, selection: true))
        precondition(transform.selection == "pinned")
        let stale = transform.token
        select(7, 4)
        precondition(!transform.insert("stale", token: stale))
        precondition(read(field, "AXValue") as? String == "pinned text")
        precondition(transform.capture(practice, selection: true))
        let selected = transform.token
        precondition(transform.insert("note", token: selected))
        precondition(!transform.insert("twice", token: selected))
        precondition(read(field, "AXValue") as? String == "pinned note")
        print("Only the reviewed selection changed. Stale and repeated replacements refused.")
        // A new foreground editor must never receive the pinned transcript.
        let other = Process()
        other.executableURL = URL(fileURLWithPath: CommandLine.arguments[2])
        other.standardInput = Pipe()
        try other.run()
        defer { if other.isRunning { other.terminate(); other.waitUntilExit() } }
        let secondApp = AXUIElementCreateApplication(other.processIdentifier)
        var otherField: AXUIElement?
        for _ in 0..<60 {
            if let windows = read(secondApp, "AXWindows") as? [AXUIElement],
               let window = windows.first, let editor = findEditor(window) {
                otherField = editor
                break
            }
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        }
        guard let otherField, let foreground = NSRunningApplication(processIdentifier: other.processIdentifier)
        else { fatalError("Input fixture needs an accessible text field") }
        foreground.activate()
        RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        precondition(foreground.isActive)
        precondition(read(otherField, "AXValue") as? String == "Example")
        precondition(pin.insert(" again", token: current))
        precondition((read(field, "AXValue") as? String)?.contains("again") == true)
        precondition(foreground.isActive && pin.token == current)
        precondition(read(otherField, "AXValue") as? String == "Example")
        fixture.terminate()
        fixture.waitUntilExit()
        precondition(!pin.insert("gone", token: current))
        precondition(read(otherField, "AXValue") as? String == "Example")
        print("Pinned field received text once. Stale and closed targets refused.")
    }

    static func findEditor(_ element: AXUIElement) -> AXUIElement? {
        if read(element, "AXRole") as? String == "AXTextField" { return element }
        return (read(element, "AXChildren") as? [AXUIElement])?.compactMap(findEditor).first
    }

    static func read(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
        var value: CFTypeRef?
        AXUIElementCopyAttributeValue(element, key as CFString, &value)
        return value
    }
}
