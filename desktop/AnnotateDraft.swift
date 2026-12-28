import SwiftUI

struct AnnotateDraft: View {
    @ObservedObject var model: VoiceModel

    var body: some View {
        if let pending = model.pendingAnnotation {
            HStack(spacing: 12) {
                Preview(data: pending.image)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Flow Ask · Codex").font(.headline)
                    if !pending.words.isEmpty {
                        Text(verbatim: pending.words).font(.caption).lineLimit(2).help(pending.words)
                    }
                    if let target = model.annotationDestination, model.annotation == nil {
                        let chat = target.name.map(model.title) ?? "New conversation"
                        Button { model.attachAnnotation(to: target) } label: {
                            Text(verbatim: "Attach to \(chat)").lineLimit(1).truncationMode(.middle)
                        }
                        .help(target.name ?? "New conversation")
                    } else if model.annotation != nil {
                        Text("Remove the attached image or choose another conversation.").font(.caption)
                    }
                }
                Spacer(minLength: 0)
                Button("Discard", action: model.discardAnnotation)
            }
        }
        if let image = model.annotation {
            HStack(spacing: 12) {
                Preview(data: image)
                Text(verbatim: "Attached to " + (model.conversation.map(model.title) ?? "New conversation"))
                    .lineLimit(1).truncationMode(.middle).font(.callout)
                Spacer(minLength: 0)
                Button("Remove image", action: model.removeImage)
            }
        }
    }

    private struct Preview: View {
        let data: Data
        private final class Zoom: ObservableObject { @Published var shown = false }
        @StateObject private var zoom = Zoom()

        var body: some View {
            if let image = NSImage(data: data) {
                Button { zoom.shown = true } label: {
                    Image(nsImage: image).resizable().scaledToFit().frame(width: 88, height: 60)
                }.buttonStyle(.plain).accessibilityLabel("Review annotation")
                    .popover(isPresented: $zoom.shown) {
                        Image(nsImage: image).resizable().scaledToFit().frame(maxWidth: 620, maxHeight: 440)
                    }
            }
        }
    }
}
