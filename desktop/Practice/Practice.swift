import AppKit

#if FLOW_COMPUTER_PLANS
// Each color is an independent, single-step counter. The total and the
// sequence below remain visible so a person can also check the result.
@MainActor
private final class PressCounter: NSView {
    private static let maximum = 999_999
    private static let valueIncrement = NSAccessibility.Attribute(rawValue: "AXValueIncrement")
    private let button: NSButton
    private let amount = NSTextField(labelWithString: "0")
    private var count = 0

    init(button: NSButton) {
        self.button = button
        super.init(frame: NSRect(x: 0, y: 0, width: 96, height: 60))
        widthAnchor.constraint(equalToConstant: 96).isActive = true
        heightAnchor.constraint(equalToConstant: 60).isActive = true
        amount.frame = NSRect(x: 4, y: 40, width: 88, height: 18)
        amount.font = .monospacedDigitSystemFont(ofSize: 13, weight: .medium)
        amount.alignment = .center
        amount.textColor = .secondaryLabelColor
        amount.setAccessibilityElement(false)
        addSubview(amount)
        button.frame = NSRect(x: 2, y: 1, width: 92, height: 39)
        addSubview(button)

        setAccessibilityElement(true)
        setAccessibilityRole(.incrementor)
        setAccessibilityLabel(button.title + " presses")
        setAccessibilityEnabled(true)
        setAccessibilityMinValue(NSNumber(value: 0))
        setAccessibilityMaxValue(NSNumber(value: Self.maximum))
        setAccessibilityValue(NSNumber(value: count))
        button.setAccessibilitySubrole(.incrementArrow)
        button.setAccessibilityParent(self)
        // AppKit can expose the cell as the accessible button. Linking
        // the view itself would insert an AXUnknown intermediary.
        if let arrow = NSAccessibility.unignoredDescendant(of: button) {
            setAccessibilityIncrementButton(arrow)
            setAccessibilityChildren([arrow])
        }
    }

    required init?(coder: NSCoder) { fatalError("PressCounter requires a button") }

    // AppKit has no typed accessor for the AXValueIncrement attribute.
    @available(macOS, deprecated: 10.10)
    override func accessibilityAttributeNames() -> [NSAccessibility.Attribute] {
        super.accessibilityAttributeNames() + [Self.valueIncrement]
    }

    @available(macOS, deprecated: 10.10)
    override func accessibilityAttributeValue(_ attribute: NSAccessibility.Attribute) -> Any? {
        if attribute == Self.valueIncrement { return NSNumber(value: 1) }
        return super.accessibilityAttributeValue(attribute)
    }

    override func accessibilityPerformIncrement() -> Bool {
        button.isEnabled && button.accessibilityPerformPress()
    }

    func increment() -> Bool {
        guard count < Self.maximum else { return false }
        update(count + 1)
        return true
    }

    func reset() { update(0) }

    private func update(_ value: Int) {
        count = value
        amount.stringValue = String(value)
        button.isEnabled = value < Self.maximum
        setAccessibilityValue(NSNumber(value: value))
        NSAccessibility.post(element: self, notification: .valueChanged)
    }
}
#endif

@main
@MainActor
final class Practice: NSObject, NSApplicationDelegate {
    private let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 320, height: 286),
        styleMask: [.titled, .closable], backing: .buffered, defer: false)
    private let counter = NSTextField(labelWithString: "0")
    private var presses = 0
    private let note = NSTextField()
    private let sequence = NSTextField(labelWithString: "Click Blue, then click Green.")
#if FLOW_COMPUTER_PLANS
    private var counters = [PressCounter]()
#endif

    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let delegate = Practice()
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // The parent owns the write end. A crash or force quit also closes it.
        DispatchQueue.global().async {
            _ = FileHandle.standardInput.readDataToEndOfFile()
            exit(0)
        }

        // This programmatic accessory app has no storyboard Edit menu.
        // Give the field editor the standard Paste command for dictation.
        let menu = NSMenu()
        menu.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = NSMenu(title: "Flow Practice")
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        menu.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = edit
        NSApp.mainMenu = menu

        window.title = "Flow Practice"
        window.appearance = NSAppearance(named: .aqua)
        window.backgroundColor = NSColor(srgbRed: 0.98, green: 0.98, blue: 1, alpha: 1)
        window.isReleasedWhenClosed = false
        window.animationBehavior = .none

        let accent = NSColor(srgbRed: 0.27, green: 0.29, blue: 0.79, alpha: 1)
        let caption = NSTextField(labelWithString: "Button presses")
        caption.font = .systemFont(ofSize: 14, weight: .medium)
        caption.textColor = .secondaryLabelColor
        counter.font = .monospacedDigitSystemFont(ofSize: 52, weight: .semibold)
        counter.textColor = NSColor(srgbRed: 0.09, green: 0.10, blue: 0.21, alpha: 1)
        counter.setAccessibilityLabel("Button presses")

        let buttons = NSStackView()
        buttons.spacing = 8
        for title in ["Blue", "Green", "Reset"] {
            let button = NSButton(title: title, target: self, action: #selector(pressed(_:)))
            button.setAccessibilityLabel(title)
            button.controlSize = .large
            if title != "Reset" { button.bezelColor = title == "Blue" ? accent : .systemGreen }
#if FLOW_COMPUTER_PLANS
            if title != "Reset" {
                let counter = PressCounter(button: button)
                counters.append(counter)
                buttons.addArrangedSubview(counter)
                continue
            }
#endif
            button.widthAnchor.constraint(equalToConstant: 82).isActive = true
            buttons.addArrangedSubview(button)
        }
        sequence.font = .systemFont(ofSize: 13)
        sequence.textColor = .secondaryLabelColor
        sequence.lineBreakMode = .byTruncatingHead
        sequence.widthAnchor.constraint(lessThanOrEqualToConstant: 288).isActive = true
#if FLOW_COMPUTER_PLANS
        note.placeholderString = "Try dictation here"
#else
        note.placeholderString = "Set Note to hello"
#endif
        note.setAccessibilityLabel("Note")
        note.widthAnchor.constraint(equalToConstant: 262).isActive = true
        note.bezelStyle = .roundedBezel
        note.controlSize = .large
        let stack = NSStackView(views: [caption, counter, buttons, sequence, note])
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = 12
        stack.setCustomSpacing(2, after: caption)
        stack.translatesAutoresizingMaskIntoConstraints = false
        let content = window.contentView!
        content.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: content.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: content.centerYAnchor),
        ])

        if let frame = window.screen?.visibleFrame {
            window.setFrameOrigin(NSPoint(x: frame.maxX - window.frame.width - 24,
                                          y: floor(frame.midY - window.frame.height / 2)))
        }
        window.orderFrontRegardless()
    }

    @objc private func pressed(_ sender: NSButton) {
#if FLOW_COMPUTER_PLANS
        if sender.title == "Reset" {
            counters.forEach { $0.reset() }
        } else {
            guard let counter = sender.superview as? PressCounter, counter.increment() else { return }
        }
#endif
        if sender.title == "Reset" { note.stringValue = "" }
        presses = sender.title == "Reset" ? 0 : presses + 1
        let previous = String(sequence.stringValue.suffix(80))
        sequence.stringValue = presses <= 1 ? sender.title : previous + " → " + sender.title
        counter.stringValue = String(presses)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
