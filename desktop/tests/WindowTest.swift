import AppKit

@main
struct WindowTest {
    @MainActor static func main() {
        let app = NSApplication.shared
        let main = NSWindow(contentRect: NSRect(x:0,y:0,width:684,height:612),styleMask:[.titled,.closable],backing:.buffered,defer:false)
        let slot = NSView(frame:main.contentView!.bounds)
        main.contentView!.addSubview(slot)
        let count = app.windows.filter{$0 is NSPanel == false}.count
        let host = Unmanaged.passUnretained(slot).toOpaque()
        flowShowWorkspace(0, host)
        RunLoop.current.run(until:Date().addingTimeInterval(0.25))
        precondition(slot.subviews.count == 1)
        let first = slot.subviews[0]
        precondition(first.window === main)
        flowShowWorkspace(1, host)
        RunLoop.current.run(until:Date().addingTimeInterval(0.25))
        precondition(slot.subviews.count == 1 && slot.subviews.first === first)
        precondition(app.windows.filter{$0 is NSPanel == false}.count == count)
        flowCloseWorkspace()
        precondition(slot.subviews.isEmpty)
        print("Ask and Computer Use stayed in one window")
    }
}
