import SwiftUI

struct Composer: View {
    @ObservedObject var model: VoiceModel
    let listening: Bool
    let holding: Bool
    @FocusState private var focused: Bool

    private var ask: Bool { model.mode == .ask }
    private var recording: Bool { model.phase == .recording }

    var body: some View {
        VStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 14) {
                if model.idle {
                    TextField(ask ? "Ask a question or record your voice…" : (model.options.browser ? "Open a website or describe a browser task…" : "Click Blue, then click Green…"),
                              text: $model.draft, axis: .vertical)
                        .font(.system(size: 15)).textFieldStyle(.plain)
                        .lineLimit(2...5).focused($focused)
                        .disabled(!model.ready).accessibilityLabel(ask ? "Question" : "Command")
                    HStack(spacing: 11) {
                        Button(action: model.record) {
                            Label("Record", systemImage: "mic.fill")
                        }.buttonStyle(ActionStyle(main: model.text.isEmpty))
                            .keyboardShortcut("r", modifiers: [.command, .shift])
                            .disabled(!model.ready || listening).help("Record with Flow (⇧⌘R)")
                        if !model.draft.isEmpty {
                            Button("Clear") { model.draft = "" }.buttonStyle(.plain).foregroundStyle(Color.muted)
                        }
                        Spacer()
                        Button(action: model.submit) {
                            Label(ask ? "Send to Codex" : (model.computerMode == .tasks ? "Review task" : "Review steps"), systemImage: ask ? "arrow.up" : "scope")
                        }.buttonStyle(ActionStyle(main: !model.text.isEmpty)).keyboardShortcut(.return, modifiers: .command)
                            .disabled(!model.ready || model.text.isEmpty || holding)
                    }
                } else {
                    progress
                }
            }
            .padding(16).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.paper, in: RoundedRectangle(cornerRadius: 18))
            .overlay(RoundedRectangle(cornerRadius: 18)
                .stroke(focused || !model.idle ? Color.violet.opacity(0.65) : Color.hairline, lineWidth: 1.2))
            .shadow(color: .black.opacity(0.055), radius: 10, y: 4)
            Text(footer).font(.system(size: 12)).foregroundStyle(Color.muted)
                .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var footer: String {
        if recording { return "Flow is recording. Finish within 90 seconds or cancel to discard." }
        if model.phase == .pressing { return "Stopping cannot undo a press already sent." }
        if ask {
            return model.text.isEmpty ? "You can review every question before sending."
                : "Sending lets Codex read this project and its instructions and save this conversation."
        }
        if model.computerMode == .tasks { return "You’ll review the task before Flow starts." }
        return "Only a separate approval can press each button."
    }

    @ViewBuilder private var progress: some View {
        HStack(spacing: 12) {
            if recording {
                Circle().fill(Color.red).frame(width: 11, height: 11)
            } else { ProgressView().controlSize(.small) }
            Text(model.phase.label).font(.system(size: 16, weight: .semibold))
            if recording { Text(model.started, style: .timer).monospacedDigit().foregroundStyle(Color.muted) }
            Spacer()
        }.frame(minHeight: 36)
        if model.phase == .asking || model.phase == .inspecting {
            Text(model.text).foregroundStyle(Color.muted).lineLimit(3)
        }
        HStack {
            Button("Cancel", action: model.cancel).keyboardShortcut(.cancelAction).buttonStyle(ActionStyle())
            Spacer()
            if recording {
                Button(action: model.finish) {
                    Label("Finish recording", systemImage: "stop.fill")
                }.buttonStyle(ActionStyle(main: true)).keyboardShortcut("r", modifiers: [.command, .shift])
            }
        }
    }
}
