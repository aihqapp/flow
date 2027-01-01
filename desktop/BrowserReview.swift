import SwiftUI

struct BrowserHelp: View {
    var body: some View {
        DisclosureGroup("Browser commands") {
            VStack(alignment: .leading, spacing: 5) {
                Text("Open https://example.org, then read page. Separate steps with “then” or a new line.")
                Text("Click Next · Wait for Details · Read page · Scroll down 320")
                Text("Draft Subject with hello keeps the draft local. Submit Subject with hello requires a supported form and separate confirmation of the destination and exact value.")
                Text("Review the destination before navigation. Flow stops if a page changes unexpectedly or hides an action’s effect.")
            }.frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
        }.font(.callout)
    }
}
