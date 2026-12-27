import AppKit

// This second app exists only for the offline live pass. Report events delivered
// to our own window. Never monitor the desktop or record typed characters.
final class InputWindow: NSWindow {
    override func sendEvent(_ event: NSEvent) {
        func report(_ line: String) {
            FileHandle.standardOutput.write(Data((line + "\n").utf8))
        }
        let point = event.locationInWindow
        let position = "\(Int(point.x.rounded())) \(Int((frame.height - point.y).rounded()))"
        switch event.type {
        case .keyDown where event.keyCode == 123 && event.modifierFlags.contains(.shift):
            report("shift-left")
        case .mouseMoved where position == "55 65": report("move " + position)
        case .leftMouseDown:
            if position == "80 90", (firstResponder as? NSTextView)?.string.contains("sample") == true {
                report("typed")
            }
            report(event.clickCount == 2 ? "double " + position : "down " + position)
        case .rightMouseDown: report("right-down " + position)
        case .rightMouseUp: report("right-up " + position)
        case .leftMouseDragged: report("drag " + position)
        case .leftMouseUp: report("up " + position)
        case .scrollWheel where event.scrollingDeltaY < 0: report("scroll-down")
        default: break
        }
        super.sendEvent(event)
    }
}

@main @MainActor
final class InputFixture: NSObject, NSApplicationDelegate {
    let window = InputWindow(contentRect: NSRect(x: 0, y: 0, width: 360, height: 280),
                             styleMask: [.titled], backing: .buffered, defer: false)

    static func main() {
        let application = NSApplication.shared
        application.setActivationPolicy(.accessory)
        let fixture = InputFixture()
        application.delegate = fixture
        withExtendedLifetime(fixture) { application.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        DispatchQueue.global().async {
            _ = FileHandle.standardInput.readDataToEndOfFile()
            exit(0)
        }
        window.title = "Flow input test"
        window.acceptsMouseMovedEvents = true
        window.animationBehavior = .none
        let field = NSTextField(frame: NSRect(x: 20, y: 20, width: 320, height: 30))
        field.stringValue = "Example"
        window.contentView!.addSubview(field)
        window.initialFirstResponder = field
        window.center()
        window.orderFrontRegardless()
    }
}
