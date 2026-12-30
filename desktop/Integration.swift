import Combine
import SwiftUI

// Rune owns the NSWindow and provides a borrowed native container for the
// selected pane. A user-started Computer Use session may float above it.
@_cdecl("flow_show_workspace")
@MainActor public func flowShowWorkspace(_ mode: UInt8, _ container: UnsafeMutableRawPointer,
                                         _ grillMe: Bool, _ handsFree: Bool,
                                         _ microphone: UnsafePointer<UInt8>?, _ length: Int,
                                         _ avoidBluetooth: Bool) {
    guard mode <= 1 else { return }
    let slot = Unmanaged<NSView>.fromOpaque(container).takeUnretainedValue()
    FlowWorkspace.shared.show(mode == 0 ? .ask : .computer, in: slot) { model in
        model.handsFreeMicrophone = length == 0 ? nil :
            String(decoding: UnsafeBufferPointer(start: microphone, count: length), as: UTF8.self)
        model.avoidBluetooth = avoidBluetooth
        guard mode == 0 else { return }
        model.setGrillLab(grillMe)
        model.setHandsFreeLab(handsFree)
    }
}

// The editor hands off only the rendered still and optional narration.
// No file path, OpenCode session ID or automatic submission crosses this bridge.
@_cdecl("flow_review_annotation")
@MainActor public func flowReviewAnnotation(_ bytes: UnsafePointer<UInt8>, _ count: Int,
                                           _ text: UnsafePointer<UInt8>, _ length: Int) -> Bool {
    guard (1...1_048_576).contains(count), (0...65_536).contains(length),
          let words = String(bytes: UnsafeBufferPointer(start: text, count: length), encoding: .utf8)
    else { return false }
    return FlowWorkspace.shared.reviewAnnotation(Data(bytes: bytes, count: count), words: words)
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
#if FLOW_COMPUTER_PLANS
    private var computerPanel: ComputerPanel?

    func startConversation(_ model: VoiceModel) {
        guard current === model, model.mode == .computer else { return }
        if model.conversationActive { computerPanel?.orderFrontRegardless(); return }
        guard !listener.active, !listener.holding else { return }
        model.beginComputerConversation()
        guard model.conversationActive else { return }
        let panel = ComputerPanel(model: model, listener: listener, screen: view?.window?.screen)
        computerPanel = panel
        panel.orderFrontRegardless()
    }

    func stopConversation() {
        guard let panel = computerPanel else { return }
        computerPanel = nil
        panel.stopSession()
    }
#endif

    fileprivate func reviewAnnotation(_ image: Data, words: String) -> Bool {
        // Switching panes would otherwise stop an active task or listener.
        guard current?.idle != false, !listener.active, !listener.holding else { return false }
        return askModel().reviewAnnotation(image, words: words)
    }

    private func askModel() -> VoiceModel {
        if let model = models[.ask] { return model }
        let model = VoiceModel()
        models[.ask] = model
        model.launch()
        return model
    }

    func show(_ mode: Mode, in slot: NSView, configure: (VoiceModel) -> Void) {
        if let current, current.mode == mode, view?.superview === slot {
            configure(current)
            return
        }
        leave()
        let model: VoiceModel
        if let existing = models[mode] {
            model = existing
            model.checkHex()
            if mode == .computer { model.targets.refresh() }
        } else if mode == .ask {
            model = askModel()
        } else {
            model = VoiceModel()
            models[mode] = model
            model.selectMode(mode)
            model.checkHex()
        }
        current = model
        configure(model)
        if mode == .ask { model.showAsk() }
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
#if FLOW_COMPUTER_PLANS
        stopConversation()
#endif
        listener.stop()
        listener.reply = ""
        if let current {
            if current.mode == .ask { current.leaveAsk() }
            current.setAutomaticTextPlanning(false)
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

final class WorkspaceHost: NSHostingView<WorkspaceView> {
    private var windowFocus: AnyCancellable?

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        windowFocus = nil
        guard let window else { return }
        // A sheet can take Esc away from the preview while Flow remains active.
        // Observe only the workspace window, never a popover losing its own key status.
        let center = NotificationCenter.default
        windowFocus = center.publisher(for: NSWindow.willBeginSheetNotification, object: window)
            .merge(with: center.publisher(for: NSWindow.didResignKeyNotification, object: window))
            .sink { [weak self] _ in
                guard let model = self?.rootView.model, model.handsFree else { return }
                model.endVoiceChat()
            }
    }

    // Rune's main menu has no Edit menu. Send these keys only to an editor
    // inside the native pane. Window shortcuts remain Rune's responsibility.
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
