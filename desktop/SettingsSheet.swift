import SwiftUI

@MainActor
func presentSettingsSheet<Content: View>(_ title: String, size: NSSize,
                                         content: (@escaping () -> Void) -> Content) {
    guard let parent = NSApp.keyWindow ?? NSApp.mainWindow, parent.attachedSheet == nil else { return }
    let sheet = NSWindow(contentRect: NSRect(origin: .zero, size: size),
                         styleMask: [.titled], backing: .buffered, defer: false)
    sheet.isReleasedWhenClosed = false
    sheet.appearance = parent.appearance
    sheet.title = title
    let host = NSHostingView(rootView: content { [weak sheet] in
        if let sheet { sheet.sheetParent?.endSheet(sheet) }
    })
    host.sizingOptions = [.preferredContentSize, .minSize, .maxSize]
    sheet.contentView = host
    parent.beginSheet(sheet) { _ in sheet.contentView = nil }
}
