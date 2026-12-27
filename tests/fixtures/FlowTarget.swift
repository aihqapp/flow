import AppKit

// A single disposable window. Never activate the app or make it key.
final class FlowTarget: NSObject, NSApplicationDelegate {
    let window = NSWindow(
        contentRect: NSRect(x: 80, y: 80, width: 240, height: 100),
        styleMask: [.titled], backing: .buffered, defer: false)
    let state = URL(fileURLWithPath: CommandLine.arguments[1])
    var clicks = 0

    func applicationDidFinishLaunching(_ notification: Notification) {
        let button = NSButton(title: "Blue", target: self, action: #selector(pressed))
        button.setAccessibilityLabel("Blue")
        button.bezelColor = .systemBlue
        button.frame = NSRect(x: 50, y: 30, width: 140, height: 40)
        window.contentView!.addSubview(button)
        window.title = "Flow Target"
        window.animationBehavior = .none
        window.orderFrontRegardless()
        publish()

        // Exit even if the Rust test process dies without running Drop.
        DispatchQueue.global().async {
            _ = FileHandle.standardInput.readDataToEndOfFile()
            exit(0)
        }
    }

    @objc func pressed() {
        clicks += 1
        publish()
    }

    private func publish() {
        try! "\(window.windowNumber) \(clicks)".write(to: state, atomically: true, encoding: .utf8)
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let target = FlowTarget()
app.delegate = target
app.run()
