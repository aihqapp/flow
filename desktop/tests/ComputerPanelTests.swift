#if FLOW_COMPUTER_PLANS
import AppKit
import SwiftUI

/// Synthetic window metadata and a disposable workspace. No microphone,
/// user app input, AX permission, or real planner is needed.
@main
struct ComputerPanelTests {
    @MainActor static func main() {
        geometry()
        let app = NSApplication.shared
        let hostWindow = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 680, height: 640),
                                  styleMask: [.titled], backing: .buffered, defer: false)
        let slot = hostWindow.contentView!
        let raw = Unmanaged.passUnretained(slot).toOpaque()
        let sample = "Disposable microphone"
        Array(sample.utf8).withUnsafeBufferPointer {
            flowShowWorkspace(1, raw, false, false, $0.baseAddress, $0.count, true)
        }
        defer { flowCloseWorkspace() }
        guard let host = slot.subviews.first as? NSHostingView<WorkspaceView> else { fatalError("No workspace") }
        let model = host.rootView.model
        let listener = host.rootView.listener
        precondition(model.handsFreeMicrophone == sample && model.avoidBluetooth)
        precondition(!listener.active && !model.conversationActive)
        // Wait for the unbundled test controller to fail before measuring
        // the composer. A connection error adds a separate visible message.
        for _ in 0..<100 where model.connecting {
            RunLoop.current.run(until: Date().addingTimeInterval(0.01))
        }
        model.draft = "Keep my previous draft"
        let workspace = FlowWorkspace.shared
        workspace.startConversation(model)
        RunLoop.current.run(until: Date().addingTimeInterval(0.15))
        let panels = app.windows.compactMap { $0 as? ComputerPanel }.filter(\.isVisible)
        precondition(panels.count == 1 && model.conversationActive && !listener.active && model.draft.isEmpty)
        let panel = panels[0]
        precondition(panel.styleMask.contains(.nonactivatingPanel) && !panel.hidesOnDeactivate)
        precondition(panel.canBecomeKey && !panel.canBecomeMain && !panel.isKeyWindow)
        precondition(panel.frame.width <= 390 && panel.frame.height < 90, "Unexpected composer size \(panel.frame)")
        workspace.startConversation(model)
        precondition(app.windows.filter { $0 is ComputerPanel && $0.isVisible }.count == 1)
        // Address the panel directly. Never post a global event.
        for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let click = NSEvent.mouseEvent(with: kind, location: NSPoint(x: 160, y: 24),
                modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: panel.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 0.7)!
            panel.sendEvent(click)
        }
        RunLoop.current.run(until: Date().addingTimeInterval(0.1))
        precondition(panel.firstResponder is NSText && panel.isKeyWindow)
        // Simulate the speech adapter's callbacks without acquiring a mic.
        listener.receiveConversation(.activity, model: model)
        RunLoop.current.run(until: Date().addingTimeInterval(0.15))
        precondition(panel.frame.width < 180 && panel.frame.height < 90 && listener.holding)
        listener.receiveConversation(.transcript("Stop"), model: model)
        precondition(!model.conversationActive && !panel.isVisible && !listener.active)
        precondition(model.draft == "Keep my previous draft")
        workspace.startConversation(model)
        flowLeaveWorkspace()
        precondition(!model.conversationActive && !listener.active)
        precondition(!app.windows.contains { $0 is ComputerPanel && $0.isVisible })
        print("Panel session starts explicitly, retains the draft, leaves the mic off and closes on Stop and pane exit")
    }

    @MainActor static func geometry() {
        let window = CGRect(x: -880, y: 200, width: 600, height: 410)
        let target = CGRect(x: -820, y: 254, width: 62, height: 31)
        func row(_ id: UInt32, _ owner: Int32, _ frame: CGRect) -> [String: Any] {
            [kCGWindowNumber as String: id, kCGWindowOwnerPID as String: owner, kCGWindowLayer as String: 0,
             kCGWindowBounds as String: frame.dictionaryRepresentation]
        }
        let hint = TaskGuidance(pid: 400, window_id: 51, launched: 900,
            bounds: .init(x: target.minX, y: target.minY, width: target.width, height: target.height),
            window_bounds: .init(x: window.minX, y: window.minY, width: window.width, height: window.height),
            label: "A result")
        let current = row(51, 400, window)
        func visible(_ windows: [[String: Any]], pid: Int32 = 400, launch: UInt64 = 900) -> CGRect? {
            ResultMark.visibleTarget(hint, frontPID: pid, launched: launch, windows: windows, ignoring: 99)
        }
        precondition(visible([current]) == target)
        precondition(visible([current], pid: 401) == nil)
        precondition(visible([current], launch: 901) == nil)
        precondition(visible([row(51, 400, window.offsetBy(dx: 1, dy: 0))]) == nil)
        precondition(visible([row(52, 400, window)]) == nil)
        precondition(visible([row(53, 401, target), current]) == nil)
        precondition(visible([row(99, 401, target), current]) == nil)
        precondition(visible([row(99, getpid(), target), current]) == target)
        let room = CGRect(x: 0, y: 0, width: 1000, height: 600)
        let toolbar = CGRect(x: 390, y: 530, width: 50, height: 40)
        let pill = CGRect(x: 450, y: 510, width: 150, height: 80)
        let mark = ResultMark.placement(for: toolbar, in: room, avoiding: pill)
        precondition(mark != nil && mark!.maxX < toolbar.minX && !mark!.intersects(pill))
        precondition(ResultMark.placement(for: toolbar, in: room, avoiding: room) == nil)
        print("Result marks reject stale processes, moved windows, switched apps and occlusion")
    }
}
#endif
