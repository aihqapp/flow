import AppKit
import SwiftUI

@MainActor private final class PreviewMic: ConversationInput {
    let hasPendingSpeech = false
    let possibleSpeech = false
    func start(device: String?, avoidBluetooth: Bool, receive: @escaping (ConversationMic.Event) -> Void) -> Bool {
        receive(.ready)
        receive(.speech)
        receive(.finished(Data([0, 0])))
        return true
    }
    func stop() {}
    func finish() {}
    func limit(to seconds: Int?) {}
    func retry() {}
}

@main
struct WindowTest {
    @MainActor static func main() async throws {
        if CommandLine.arguments.dropFirst() == ["desktop"] {
            let request = try JSONSerialization.jsonObject(with: Data((readLine() ?? "").utf8)) as! [String: Any]
            switch request["op"] as? String {
            case "providers":
                print(#"{"event":"providers","selected":"codex","providers":[{"id":"codex","label":"Fixture","installed":true,"ask":true,"rewrite":true,"planner":true}]}"#)
            case "list": print(#"{"event":"list","key":"fixture","threads":{}}"#)
            case "interruption": print(#"{"event":"transcript","text":"Keep this draft"}"#)
            default: fatalError("Unexpected workspace request")
            }
            return
        }
        let image = testWorkspace()
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        precondition(setenv("FLOW_ENGINE_DIR", directory.path, 1) == 0)
        try await testHandsFreeFocus(directory)
        let store = SettingsStore.current
        precondition(store.folder.path == directory.path)
        let account = LinkedAccount(client: "offline-fixture", user: "offline-fixture")
        try store.write(JSONEncoder().encode(account), to: store.accountFile)
        let avatar = GoogleAvatar(store: store)
        await avatar.refresh(for: account, link: "fixture") { _ in image }?.value
        // This profile has no OAuth client. Only its local thumbnail can
        // reach the header before any connection to Drive.
        flowSyncStart()
        precondition(flowAccountBadge() == GoogleAccountBadge.linked)
        precondition(flowAccountPhotoRevision() > 0)
        let size = 84 * 84 * 4
        var buffer = [UInt8](repeating: 0, count: size)
        precondition(flowAccountPhoto(&buffer, size) == size)
        precondition(buffer[3] == 255)
        print("Header loaded the linked Google thumbnail offline")
    }

    @MainActor static func testHandsFreeFocus(_ project: URL) async throws {
        let model = VoiceModel(executable: Bundle.main.executableURL!, makeMic: { PreviewMic() }, appIsActive: { true })
        defer { model.shutdown() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 684, height: 612),
                              styleMask: [.titled], backing: .buffered, defer: false)
        window.contentView = WorkspaceHost(rootView: WorkspaceView(model: model, listener: ContinuousListener()))
        let other = NSPanel(contentRect: .zero, styleMask: [.nonactivatingPanel], backing: .buffered, defer: false)
        let center = NotificationCenter.default
        func waitFor(_ ready: () -> Bool) async throws {
            for _ in 0..<300 {
                if ready() { return }
                try await Task.sleep(for: .milliseconds(10))
            }
            fatalError("Hands-free window fixture timed out")
        }
        model.providers.refresh()
        model.selectProject(project)
        model.setHandsFreeLab(true)
        try await waitFor { model.ready && model.canSendQuestion }
        for event in [NSWindow.didResignKeyNotification, NSWindow.willBeginSheetNotification] {
            model.draft = ""
            model.startHandsFree()
            try await waitFor { model.autoSendPending }
            center.post(name: event, object: other)
            precondition(model.autoSendPending)
            center.post(name: event, object: window)
            precondition(!model.voiceChat && !model.monitoring && !model.autoSendPending)
            precondition(model.idle && model.turns.isEmpty && model.draft == "Keep this draft")
        }
        model.startVoiceChat()
        center.post(name: NSWindow.didResignKeyNotification, object: window)
        precondition(model.voiceChat && !model.handsFree && model.draft == "Keep this draft")
        print("Ask window focus and sheets cancelled only hands-free delivery and kept the draft")
    }

    @MainActor static func testWorkspace() -> Data {
        let app = NSApplication.shared
        let main = NSWindow(contentRect: NSRect(x:0,y:0,width:684,height:612),styleMask:[.titled,.closable],backing:.buffered,defer:false)
        let slot = NSView(frame:main.contentView!.bounds)
        main.contentView!.addSubview(slot)
        let count = app.windows.filter{$0 is NSPanel == false}.count
        let host = Unmanaged.passUnretained(slot).toOpaque()
        flowShowWorkspace(0, host, false, false, nil, 0, false)
        RunLoop.current.run(until:Date().addingTimeInterval(0.25))
        precondition(slot.subviews.count == 1)
        let first = slot.subviews[0]
        precondition(first.window === main)
        flowShowWorkspace(1, host, false, false, nil, 0, false)
        RunLoop.current.run(until:Date().addingTimeInterval(0.25))
        precondition(slot.subviews.count == 1 && slot.subviews.first === first)
        precondition(app.windows.filter{$0 is NSPanel == false}.count == count)
        // Exercise the same native bridge used by both Annotate pickers.
        // Only a review draft may cross from Computer Use to Ask.
        let image = Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")!
        func review(_ words: String) -> Bool {
            Array(image).withUnsafeBufferPointer { png in
                Array(words.utf8).withUnsafeBufferPointer { text in
                    flowReviewAnnotation(png.baseAddress!, png.count, text.baseAddress!, text.count)
                }
            }
        }
        precondition(review("Check the marked line"))
        precondition(!review("Do not overwrite"))
        flowShowWorkspace(0, host, true, false, nil, 0, false)
        RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        guard let ask = slot.subviews.first as? NSHostingView<WorkspaceView> else {
            fatalError("Ask must reuse the workspace host")
        }
        precondition(ask === first && ask.window === main)
        let model = ask.rootView.model
        precondition(model.grillLab && !model.handsFreeLab)
        let microphone = "Studio • USB"
        Array(microphone.utf8).withUnsafeBufferPointer {
            flowShowWorkspace(0, host, false, true, $0.baseAddress, $0.count, true)
        }
        precondition(!model.grillLab && model.handsFreeLab)
        precondition(model.handsFreeMicrophone == microphone && model.avoidBluetooth)
        // Enabling the Lab offers a choice. It must not start listening
        // or opt an unsent annotation into automatic submission.
        precondition(!model.handsFree && !model.voiceChat && !model.autoSendPending)
        precondition(model.pendingAnnotation?.image == image)
        model.startHandsFree()
        precondition(model.idle && !model.voiceChat && !model.handsFree && !model.autoSendPending)
        flowShowWorkspace(0, host, false, false, nil, 0, false)
        precondition(!model.handsFreeLab && model.handsFreeMicrophone == nil && !model.avoidBluetooth)
        precondition(model.mode == .ask && model.idle && model.annotation == nil)
        precondition(model.pendingAnnotation?.image == image)
        precondition(model.pendingAnnotation?.words == "Check the marked line")
        model.discardAnnotation()
        precondition(model.pendingAnnotation == nil)
        print("Annotate opened one unsent Ask draft and rejected a second handoff")
        flowCloseWorkspace()
        precondition(slot.subviews.isEmpty)
        print("Ask and Computer Use stayed in one window")
        return image
    }
}
