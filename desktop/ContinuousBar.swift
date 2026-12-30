import SwiftUI

struct ContinuousBar: View {
    @ObservedObject var listener: ContinuousListener
    @ObservedObject var model: VoiceModel

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                if listener.active {
                    Label(listener.state.rawValue, systemImage: listener.state == .paused ? "mic.slash" : "waveform")
                        .foregroundStyle(listener.state == .paused ? Color.secondary : Color.red)
                    Spacer()
                    if listener.state == .paused {
                        Button("Resume mic", action: listener.resume)
                    } else {
                        if listener.recording {
                            Button("End turn", action: listener.finishTurn)
                                .help("Transcribe this turn and keep the mic on.")
                        }
                        Button("Pause mic", action: listener.pause)
                            .disabled(!listener.recording && listener.state != .transcribing)
                    }
                    Button("Stop mic", action: listener.stop)
                    if model.task != nil { Button("Stop both", action: listener.stopAll) }
                } else if !model.options.usesPlan {
                    Button { listener.start(model) } label: {
                        Label("Listen continuously", systemImage: "mic")
                    }.disabled(!model.idle && model.phase != .task)
                    Text("Flow will keep listening between drafts until stopped.")
                        .foregroundStyle(.secondary)
                    Spacer()
                }
            }
            if listener.active {
                Text(listeningHint)
                    .foregroundStyle(.secondary)
            }
            if !listener.error.isEmpty { Text(listener.error).foregroundStyle(.orange) }
            if !listener.reply.isEmpty {
                HStack {
                    TextField("Follow-up", text: $listener.reply, axis: .vertical).lineLimit(1...3)
                    if let task = model.task {
                        ReviewedReply(listener: listener, task: task)
                    } else if model.idle {
                        Button("Add to draft") {
                            model.draft = model.text.isEmpty ? listener.reply : model.text + " " + listener.reply
                            listener.reply = ""
                        }
                    }
                    Button("Discard") { listener.reply = "" }
                }
            }
        }.font(.callout).controlSize(.small).padding(.horizontal, 28).padding(.vertical, 8)
            .onDisappear {
                listener.stop()
                listener.reply = ""
            }
            .onChange(of: model.task.map(ObjectIdentifier.init)) { if TaskOptions.plansEnabled { listener.reply = "" } }
    }

    private var listeningHint: String {
        if model.options.usesPlan && model.task == nil {
            return listener.state == .paused
                ? "Resume the mic to speak or type a task below."
                : "Pause after a new command to prepare a plan. The mic stays on until you stop it."
        }
        if model.task?.plan != nil {
            return "Speech pauses the task. Review the draft to change the plan. Say “stop” to stop both."
        }
        return "Say “pause task”, “stop listening” or “stop” for both. Review all other speech."
    }
}

private struct ReviewedReply: View {
    @ObservedObject var listener: ContinuousListener
    @ObservedObject var task: FlowTask

    var body: some View {
        let id = task.promptID
        let text = listener.reply
        Group {
            switch task.stage {
            case .question: Button("Answer") { listener.submit(.answer, id, text) }
            case .working:
                if task.plan == nil || (task.plan?.binding != nil && task.plan?.interruptPending == false) {
                    Button("Replan") { listener.submit(.replan, id, text) }
                }
            case .paused: Button("Replan & resume") { listener.submit(.resume, id, text) }
            case .approval: Button("Pause to edit") { task.respond(.pause, prompt: id) }
            default: EmptyView()
            }
        }.disabled(listener.holding || !FlowTask.accepts(text))
    }
}
