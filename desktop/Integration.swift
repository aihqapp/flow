import SwiftUI

// Rune owns the NSWindow and provides a borrowed native container for the
// selected pane. AppKit retains only our view, never a second window.
@_cdecl("flow_show_workspace")
@MainActor public func flowShowWorkspace(_ mode: UInt8, _ container: UnsafeMutableRawPointer) {
    guard mode <= 1 else { return }
    let slot = Unmanaged<NSView>.fromOpaque(container).takeUnretainedValue()
    FlowWorkspace.shared.show(mode == 0 ? .ask : .computer, in: slot)
}

@_cdecl("flow_leave_workspace")
@MainActor public func flowLeaveWorkspace() {
    FlowWorkspace.shared.leave()
}

@_cdecl("flow_shutdown_workspace")
@MainActor public func flowCloseWorkspace() {
    FlowWorkspace.shared.shutdown()
}

@MainActor
final class FlowWorkspace {
    static let shared = FlowWorkspace()
    private let listener = ContinuousListener()
    private var models: [Mode: VoiceModel] = [:]
    private var current: VoiceModel?
    private var view: NSHostingView<WorkspaceView>?

    func show(_ mode: Mode, in slot: NSView) {
        if current?.mode == mode, view?.superview === slot { return }
        leave()
        let model: VoiceModel
        if let existing = models[mode] {
            model = existing
            model.checkHex()
            if mode == .computer { model.targets.refresh() }
        } else {
            model = VoiceModel()
            models[mode] = model
            model.selectMode(mode)
            if mode == .ask { model.launch() } else { model.checkHex() }
        }
        current = model
        let content = WorkspaceView(model: model, listener: listener)
        if let view {
            view.rootView = content
        } else {
            let host = WorkspaceHost(rootView: content)
            host.sizingOptions = []
            host.autoresizingMask = [.width, .height]
            view = host
        }
        if let view, view.superview !== slot {
            view.removeFromSuperview()
            view.frame = slot.bounds
            slot.addSubview(view)
        }
    }

    func leave() {
        listener.stop()
        listener.reply = ""
        if let current {
            if ![.asking, .restoring].contains(current.phase) { current.cancel() }
            current.showingTools = false
            current.showTaskHistory = false
            current.showController = false
            current.showWatches = false
            current.showControls = false
        }
        current = nil
    }

    func shutdown() {
        leave()
        for model in models.values { model.shutdown() }
        models.removeAll()
        view?.removeFromSuperview()
        view = nil
        NSApp.dockTile.badgeLabel = nil
    }
}

// Rune's main menu has no Edit menu. Send these keys only to an editor
// inside the native pane. Window shortcuts remain Rune's responsibility.
private final class WorkspaceHost: NSHostingView<WorkspaceView> {
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command,
              let editor = window?.firstResponder as? NSText, editor.isDescendant(of: self),
              let key = event.charactersIgnoringModifiers else {
            return super.performKeyEquivalent(with: event)
        }
        switch key {
        case "a": editor.selectAll(nil)
        case "c": editor.copy(nil)
        case "v": editor.paste(nil)
        case "x": editor.cut(nil)
        default: return super.performKeyEquivalent(with: event)
        }
        return true
    }
}
