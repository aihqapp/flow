import SwiftUI

@main
struct FlowVoice: App {
    @NSApplicationDelegateAdaptor(VoiceDelegate.self) private var delegate
    @StateObject private var model = VoiceModel()

    var body: some Scene {
        Window("Flow Voice", id: "workspace") {
            WorkspaceView(model: model)
                .onAppear {
                    delegate.model = model
                    model.launch()
                    NSApp.activate(ignoringOtherApps: true)
                }
                .onDisappear { model.shutdown() }
        }
        .defaultSize(width: 955, height: 668)
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentMinSize)
        .commands { CommandGroup(replacing: .newItem) {} }
    }
}

@MainActor
final class VoiceDelegate: NSObject, NSApplicationDelegate {
    weak var model: VoiceModel?
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationWillTerminate(_ notification: Notification) { model?.shutdown() }
}
