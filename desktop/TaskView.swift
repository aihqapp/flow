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
                         whenEmpty: "Resume", listening: false) { text in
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
    @ObservedObject var listener: ContinuousListener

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
                        if task.redo != nil {
                            Label("Review a prior action", systemImage: "arrow.uturn.backward.circle")
                            Text("Flow checks the original window and asks for approval before sending an inverse action. Edits you made afterwards take priority.")
                        } else if task.options.browser {
                            BrowserReview(options: task.options)
                        } else {
                        Label("\(task.target.name)  ·  PID \(task.target.id)", systemImage: "macwindow")
                            .fontWeight(.semibold)
                        Text(task.options.allowSwitch
                             ? "Flow may switch to another named app after you approve that step."
                             : "Flow will stay in one window of this app.")
                        if task.options.planner == .offline {
                            Label("Offline commands · No model sharing or screenshots", systemImage: "lock")
                        } else {
                            Label(task.options.planner == .codex ? "Codex CLI" : "Local model · " + task.options.localModel,
                                  systemImage: "network").fontWeight(.semibold)
                            Text("The planner can receive your goal, replies, steps and window content from each approved app. This may include private information.")
                            if task.options.allowSwitch {
                                Text("The planner can also see the names of running apps.")
                            }
                            Text(task.options.capturesWindow ? "Window screenshots will also be shared." : "Window screenshots are off.")
                                .fontWeight(.semibold)
                        }
                        }
                        Text("Review each step before it runs. Stopping cannot undo a completed action.")
                            .foregroundStyle(Color.muted)
                    } else {
                        Text(verbatim: task.status).font(.system(size: 15, weight: .medium))
                        if task.stage == .approval {
                            ForEach(task.actions.indices, id: \.self) { index in
                                let action = task.actions[index]
                                VStack(alignment: .leading, spacing: 6) {
                                    Text(action.name.replacingOccurrences(of: "_", with: " ").capitalized)
                                        .fontWeight(.semibold)
                                    if !action.details.isEmpty {
                                        Text(verbatim: action.details).font(.system(size: 13, design: .monospaced))
                                            .foregroundStyle(Color.muted)
                                    }
                                }.frame(maxWidth: .infinity, alignment: .leading)
                                    .padding(12).background(Color.rail, in: RoundedRectangle(cornerRadius: 10))
                            }
                            Text("Check the target and action. Approval applies to this step only.")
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
                    ApprovalButton(title: task.redo == nil ? "Start task" : "Review action", action: task.start).disabled(listener.holding)
                case .finished, .failed:
                    Spacer()
                    Button("Done", action: dismiss).buttonStyle(ActionStyle(main: true))
                default:
                    Button("Stop task", action: task.stop).keyboardShortcut(.cancelAction)
                        .disabled(task.stage == .stopping)
                    Spacer()
                    if task.redo == nil && task.stage == .working {
                        Button("Pause") { task.respond(.pause) }
                    } else if task.redo == nil && (task.stage == .approval || task.stage == .question) {
                        let id = task.promptID
                        Button("Pause") { task.respond(.pause, prompt: id) }
                    }
                    if task.stage == .approval {
                        let id = task.promptID
                        Button("Skip step") { task.respond(.deny, prompt: id) }
                        ApprovalButton(title: "Approve once") { task.respond(.approve, prompt: id) }.id(id).disabled(listener.holding)
                    }
                }
            }.buttonStyle(ActionStyle())
        }.padding(30)
    }

    @ViewBuilder private var responses: some View {
        switch task.stage {
        case .question:
            let id = task.promptID
            let followup = task.options.browser && task.status.hasPrefix("Browser session")
            if followup {
                HStack {
                    ForEach(["Undo last", "Redo", "Finish"], id: \.self) { label in
                        Button(label) { task.respond(.answer, text: label, prompt: id) }
                    }
                }.buttonStyle(ActionStyle()).disabled(listener.holding)
            }
            ReplyBox(hint: followup ? "Next browser command…" : "Answer Flow’s question…",
                     submit: followup ? "Continue" : "Answer", listening: listener.active) {
                task.respond(.answer, text: $0, prompt: id)
            }.id(id)
        case .working:
            if task.redo == nil {
                ReplyBox(hint: "Change the plan…", submit: "Replan", listening: listener.active) { task.respond(.replan, text: $0) }
            }
        case .paused:
            Text("You can take over now. Check the window before resuming or replace the remaining plan.")
                .foregroundStyle(Color.muted)
            ReplyBox(hint: "New instructions or commands…", submit: "Replan & resume",
                     whenEmpty: "Resume", listening: listener.active) { task.respond(.resume, text: $0) }.disabled(listener.holding)
        default: EmptyView()
        }
    }
}

// This separate Hex capture can only edit a response, never approve an action.
private struct ReplyBox: View {
    let hint: String
    let submit: String
    var whenEmpty: String?
    let listening: Bool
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
                    Button { voice.recordReply() } label: { Label("Record", systemImage: "mic.fill") }.disabled(listening)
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
