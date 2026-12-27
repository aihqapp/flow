import SwiftUI

// Rune owns NSApplication. Defer presentation until after the originating
// Rune frame or AppKit menu action has released its event handler.
@_cdecl("flow_show_workspace")
@MainActor public func flowShowWorkspace(_ mode: UInt8, _ returnToMain: @escaping @convention(c) () -> Void) {
    guard mode <= 1 else { return }
    DispatchQueue.main.async {
        FlowWorkspace.shared.show(mode == 0 ? .ask : .computer, returnToMain: returnToMain)
    }
}

@_cdecl("flow_shutdown_workspace")
@MainActor public func flowShutdownWorkspace() {
    FlowWorkspace.shared.shutdown()
}

@MainActor
final class FlowWorkspace: NSObject, NSWindowDelegate {
    static let shared = FlowWorkspace()
    private(set) var returnToMain: (() -> Void)?
    private var window: NSWindow?
    private var model: VoiceModel?
    private var terminating = false

    func show(_ mode: Mode, returnToMain: @escaping () -> Void) {
        guard !terminating else { return }
        self.returnToMain = returnToMain
        if let window, let model {
            // An active task, recording or review keeps its current mode.
            if window.attachedSheet == nil { model.selectMode(mode) }
            present(window)
            return
        }

        let model = VoiceModel()
        self.model = model
        model.selectMode(mode)
        if mode == .ask { model.launch() } else { model.checkHex() }
        let content = WorkspaceView(model: model)
            .onChange(of: model.mode) {
                if model.mode == .ask && model.project == nil && !model.loading { model.launch() }
            }
        let window = WorkspaceWindow(
            contentRect: NSRect(x: 0, y: 0, width: 955, height: 668),
            styleMask: [.titled, .closable, .resizable, .miniaturizable, .fullSizeContentView],
            backing: .buffered, defer: false
        )
        self.window = window
        window.title = "Flow Voice"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.contentViewController = NSHostingController(rootView: content)
        window.contentMinSize = NSSize(width: 834, height: 590)
        window.setContentSize(NSSize(width: 955, height: 668))
        window.center()
        present(window)
    }

    private func present(_ window: NSWindow) {
        if window.isMiniaturized { window.deminiaturize(nil) }
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    func windowWillClose(_ notification: Notification) {
        model?.shutdown()
        window?.contentViewController = nil
        window = nil
        model = nil
        returnToMain = nil
        NSApp.dockTile.badgeLabel = nil
    }

    func shutdown() {
        terminating = true
        window?.close()
    }
}

// Rune's main menu sends Close and Minimize to its own window, and omits
// the Edit menu. Keep those shortcuts local to the Swift workspace.
private final class WorkspaceWindow: NSWindow {
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command,
              let key = event.charactersIgnoringModifiers else {
            return super.performKeyEquivalent(with: event)
        }
        switch key {
        case "w": performClose(nil)
        case "m": performMiniaturize(nil)
        case "a": return NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: self)
        case "c": return NSApp.sendAction(#selector(NSText.copy(_:)), to: nil, from: self)
        case "v": return NSApp.sendAction(#selector(NSText.paste(_:)), to: nil, from: self)
        case "x": return NSApp.sendAction(#selector(NSText.cut(_:)), to: nil, from: self)
        default: return super.performKeyEquivalent(with: event)
        }
        return true
    }
}
