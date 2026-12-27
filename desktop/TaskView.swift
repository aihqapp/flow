import SwiftUI

// A double-click on a previous approval must not accept the next one.
private struct ApprovalButton: View {
    let title: String
    let action: () -> Void
    private final class Gate: ObservableObject { @Published var ready = false }
    @StateObject private var gate = Gate()

    var body: some View {
        Button(title, action: action).buttonStyle(ActionStyle(main: true)).disabled(!gate.ready)
            .task {
                do {
                    try await Task.sleep(for: .seconds(max(0.45, NSEvent.doubleClickInterval)))
                    gate.ready = true
                } catch { }
            }
    }
}

struct SequenceView: View {
    @ObservedObject var model: VoiceModel
    let id: UUID
    private var paused: Bool { model.phase == .paused }

    var body: some View {
        VStack(alignment: .leading, spacing: 17) {
            Label(paused ? "Sequence paused" : "Review step \(model.completed + 1) of \(model.steps.count)",
                  systemImage: paused ? "pause.circle" : "checkmark.shield")
                .font(.system(size: 20, weight: .semibold)).foregroundStyle(Color.violet)
            Text(verbatim: model.preview).font(.system(size: 15, weight: .medium))
                .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            ScrollViewReader { reader in
                ScrollView {
                    VStack(alignment: .leading, spacing: 5) {
                        ForEach(model.steps.indices, id: \.self) { i in
                            let active = i == model.completed
                            HStack(spacing: 12) {
                                Image(systemName: i < model.completed ? "checkmark.circle.fill" : "\(i + 1).circle")
                                    .font(.system(size: 18))
                                Text(verbatim: model.steps[i]).fontWeight(active ? .semibold : .regular)
                                Spacer()
                                if active { Text(paused ? "Paused" : "Next").font(.caption) }
                            }.padding(10).foregroundStyle(active ? Color.violet : Color.muted)
                                .background(active ? Color.wash : .clear, in: RoundedRectangle(cornerRadius: 10))
                                .id(i)
                        }
                    }
                }.onAppear { reader.scrollTo(model.completed, anchor: .center) }
            }
            if paused {
                ReplyBox(hint: "Replace remaining steps, or leave blank to resume…", submit: "Update steps",
                         whenEmpty: "Resume") { text in
                    model.review(text.isEmpty ? .resume : .replan, id: id, text: text)
                }
            } else {
                Text("Check the app, window and button. Each approval sends one press.")
                    .foregroundStyle(Color.muted)
            }
            HStack {
                Button("Stop", action: model.cancel).keyboardShortcut(.cancelAction)
                Spacer()
                if !paused {
                    Button("Pause & edit") { model.review(.pause, id: id) }
                    ApprovalButton(title: "Approve once") { model.review(.approve, id: id) }
                }
            }.buttonStyle(ActionStyle())
        }.padding(30)
    }
}

struct TaskView: View {
    @ObservedObject var task: FlowTask
    let dismiss: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 10) {
                if task.stage == .working || task.stage == .stopping {
                    ProgressView().controlSize(.small)
                }
                Text(task.stage.rawValue).font(.system(size: 21, weight: .semibold)).foregroundStyle(Color.violet)
                Spacer()
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Text(verbatim: task.goal).font(.system(size: 16, weight: .medium))
                        .frame(maxWidth: .infinity, alignment: .leading).padding(16)
                        .background(Color.wash, in: RoundedRectangle(cornerRadius: 12))
                    if task.stage == .review {
                        Text("Run code from this checkout and its virtual environment with your Mac permissions.")
                        Text(verbatim: task.location.path).font(.system(size: 12, design: .monospaced))
                        Text("Flow can read your screen, send content to its configured model and act across apps. Some actions can run immediately. Other actions require approval, sometimes as a group.")
                        Text("Finish any active task in the original Flow app first. Stopping cannot undo actions.")
                            .foregroundStyle(Color.muted)
                    } else {
                        Text(verbatim: task.status).font(.system(size: 15, weight: .medium))
                        if task.stage == .approval {
                            ForEach(task.actions.indices, id: \.self) { index in
                                let action = task.actions[index]
                                VStack(alignment: .leading, spacing: 6) {
                                    Text("\(index + 1). " + action.name.replacingOccurrences(of: "_", with: " ").capitalized)
                                        .fontWeight(.semibold)
                                    if !action.details.isEmpty {
                                        Text(verbatim: action.details).font(.system(size: 13, design: .monospaced))
                                            .foregroundStyle(Color.muted)
                                    }
                                }.frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(12).background(Color.rail, in: RoundedRectangle(cornerRadius: 10))
                            }
                            Text("Approve all listed actions together, skip this batch and keep planning, or stop the task.")
                                .foregroundStyle(Color.muted)
                        }
                        ForEach(task.steps.indices, id: \.self) { i in
                            HStack(alignment: .firstTextBaseline, spacing: 12) {
                                Text("\(i + 1)").monospacedDigit().foregroundStyle(Color.violet)
                                Text(verbatim: task.steps[i])
                            }.foregroundStyle(Color.muted)
                        }
                    }
                }.font(.system(size: 14)).lineSpacing(4).textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }.id(task.promptID)
            responses
            HStack {
                switch task.stage {
                case .review:
                    Button("Edit", action: dismiss).keyboardShortcut(.cancelAction)
                    Spacer()
                    ApprovalButton(title: "Trust & start task", action: task.start)
                case .finished, .failed:
                    Spacer()
                    Button("Done", action: dismiss).buttonStyle(ActionStyle(main: true))
                default:
                    Button("Stop task", action: task.stop).keyboardShortcut(.cancelAction)
                        .disabled(task.stage == .stopping)
                    Spacer()
                    if task.stage == .working {
                        Button("Pause") { task.respond(.pause) }
                    } else if task.stage == .approval || task.stage == .question {
                        let id = task.promptID
                        Button("Pause") { task.respond(.pause, prompt: id) }
                    }
                    if task.stage == .approval {
                        let id = task.promptID
                        Button("Skip batch") { task.respond(.deny, prompt: id) }
                        ApprovalButton(title: task.actions.count == 1 ? "Approve once" : "Approve batch") { task.respond(.approve, prompt: id) }.id(id)
                    }
                }
            }.buttonStyle(ActionStyle())
        }.padding(30)
    }

    @ViewBuilder private var responses: some View {
        switch task.stage {
        case .question:
            let id = task.promptID
            ReplyBox(hint: "Answer Flow’s question…", submit: "Answer") {
                task.respond(.answer, text: $0, prompt: id)
            }.id(id)
        case .working:
            ReplyBox(hint: "Change the plan…", submit: "Replan") { task.respond(.replan, text: $0) }
        case .paused:
            ReplyBox(hint: "Add instructions or resume as planned…", submit: "Resume with changes",
                     whenEmpty: "Resume") { task.respond(.resume, text: $0) }
        default: EmptyView()
        }
    }
}

// This separate Hex capture can only edit a response, never approve an action.
private struct ReplyBox: View {
    let hint: String
    let submit: String
    var whenEmpty: String?
    let send: (String) -> Void
    @StateObject private var voice = VoiceModel()
    private var text: String { voice.text }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if !voice.error.isEmpty { Text(voice.error).foregroundStyle(.orange) }
            if voice.idle {
                TextField(hint, text: $voice.draft, axis: .vertical).textFieldStyle(.plain).lineLimit(1...4)
            }
            HStack {
                if voice.idle {
                    Button { voice.recordReply() } label: { Label("Record", systemImage: "mic.fill") }
                    Spacer()
                    Button(text.isEmpty ? (whenEmpty ?? submit) : submit) {
                        send(text)
                        voice.draft = ""
                    }.buttonStyle(ActionStyle(main: true))
                        .disabled(text.isEmpty ? whenEmpty == nil : !FlowTask.accepts(text))
                } else {
                    Button("Cancel recording", action: voice.cancel)
                    Text(voice.phase.label)
                    Spacer()
                    if voice.phase == .recording {
                        Button("Finish recording", action: voice.finish).buttonStyle(ActionStyle(main: true))
                    }
                }
            }.buttonStyle(ActionStyle())
        }.padding(14).overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.hairline))
            .onDisappear { voice.shutdown() }
    }
}
