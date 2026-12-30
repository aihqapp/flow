import SwiftUI

struct BrowserHelp: View {
    let usesPlan: Bool

    var body: some View {
        DisclosureGroup("Browser commands") {
            VStack(alignment: .leading, spacing: 5) {
                Text("Open https://example.org, then read page. Separate steps with “then” or a new line.")
                if usesPlan {
                    Text("Click Next · Wait for Details · Read page · Scroll down 320")
                    Text("Draft Subject with hello keeps the draft local. Submit Subject with hello requires a supported form and separate confirmation of the destination and exact value.")
                    Text("Review the destination before navigation. Flow stops if a page changes unexpectedly or hides an action’s effect.")
                } else {
                    Text("Read selection · Find phrase · Extract links · Show controls · Extract tables")
                    Text("Click Next · Fill City with Rome · Select Country with Italy · Press enter in Search · Scroll down · Scroll up")
                    Text("New tab https://example.org · List tabs · Switch tab 1 · Close tab · Back · Forward · Reload · Wait for phrase")
                    Text("Continue with another goal, Undo last, Redo or Finish.")
                }
            }.frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
        }.font(.callout)
    }
}

struct BrowserReview: View {
    let options: TaskOptions
    var body: some View {
        Label("Temporary browser session", systemImage: "globe").fontWeight(.semibold)
        Text("Flow opens a separate Chrome, Chromium, Brave or Edge window. Use public pages only. Downloads are disabled.")
        if options.planner == .offline {
            Label("Offline commands · No model sharing", systemImage: "lock")
        } else {
            Label(options.reviewLabel, systemImage: "network")
            Text("The planner receives goals, replies, steps, tab titles and addresses, page text, links and controls. Keep personal information out of this browser.")
        }
        Text("Review each change. Finish closes all temporary tabs and clears browser undo. Website actions can persist.")
        BrowserHelp(usesPlan: options.usesPlan)
    }
}
