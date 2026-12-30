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
    @ObservedObject var model: VoiceModel
    let dismiss: () -> Void
    @ObservedObject var listener: ContinuousListener
    private final class Edit: ObservableObject {
        @Published var prompt: UUID?
        @Published var draft = ""
    }
    @StateObject private var edit = Edit()
    private var editing: Bool { edit.prompt == task.promptID }
    private var speechPending: Bool { listener.holding || !listener.reply.isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 10) {
                if task.stage == .working || task.stage == .stopping {
                    ProgressView().controlSize(.small)
                }
                Text(task.title).font(.system(size: 21, weight: .semibold)).foregroundStyle(Color.violet)
                Spacer()
                if task.plan != nil && ![.stopping, .finished, .failed].contains(task.stage) {
                    Toggle("Approve each action", isOn: Binding(
                        get: { model.reviewMode == .action }, set: model.setApproveEachAction))
                        .toggleStyle(.checkbox).font(.callout)
                        .disabled(speechPending || !task.canChangeReviewMode)
                        .help("Changing review mode pauses this task. Resume to review the remaining work again.")
                }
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
                            Label(task.options.reviewLabel,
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
                        if task.plan?.review == nil || task.status != task.goal {
                            Text(verbatim: task.status).font(.system(size: 15, weight: .medium))
                        }
                        if let plan = task.plan {
                            if let warning = task.cleanupWarning {
                                Label(warning, systemImage: "exclamationmark.triangle.fill")
                                    .foregroundStyle(.orange)
                            }
                            if task.stage == .failed && plan.pendingMode != nil {
                                Text("Flow couldn’t continue after the mode change. Check the target and request only the remaining work.")
                                    .foregroundStyle(Color.muted)
                            }
                            if let review = plan.review {
                                PlanReviewView(task: task, review: review)
                            }
                            if ![.stopping, .finished, .failed].contains(task.stage) {
                                if task.options.localVision {
                                    Button("Stop and turn off local vision", action: model.disableLocalVision)
                                }
                                if task.sharedWithPlanner {
                                    Button("Stop and revoke planner sharing", action: model.stopSharing)
                                        .help("Prevent further sharing for this task. Information already sent cannot be recalled.")
                                }
                            }
                            if !plan.receipts.isEmpty {
                                Text("Recorded steps").font(.headline)
                                ForEach(plan.receipts, id: \.ordinal) { receipt in
                                    let row = plan.reviewed[receipt.ordinal]
                                    let target = row.map { $0.target + " · " } ?? ""
                                    Text(verbatim: "\(receipt.ordinal). " + target + receipt.outcome.replacingOccurrences(of: "_", with: " "))
                                        .foregroundStyle(Color.muted)
                                }
                            }
                            if task.stage == .failed && plan.receipts.count < plan.total {
                                Text("\(plan.total - plan.receipts.count) remaining steps have no receipt. Check the target before retrying.")
                                    .foregroundStyle(Color.muted)
                            }
                        } else if task.stage == .approval {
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
                    if let step = task.undoableStep {
                        Button("Review Undo for step \(step)…") { model.reviewUndo(for: task) }
                    }
                    if task.stage == .failed && task.options.applications
                        && task.receipts.isEmpty && task.cleanupWarning == nil {
                        Button("Edit command", action: model.editFailedCommand).disabled(speechPending)
                        if let name = model.suggestedApplication(for: task) {
                            Button { model.reviewSuggestedApplication(name) } label: {
                                Text(verbatim: "Review opening " + name + " instead")
                            }.disabled(speechPending)
                        }
                    }
                    Spacer()
                    if task.stage == .finished && task.plan != nil && !listener.active {
                        Button {
                            dismiss()
                            if model.canCompose { model.record() }
                        } label: {
                            Label("Speak next", systemImage: "mic.fill")
                        }
                        .keyboardShortcut("r", modifiers: [.command, .shift])
                    }
                    Button("Done", action: dismiss).buttonStyle(ActionStyle(main: true))
                default:
                    Button(task.plan?.review == nil ? "Stop task" : "Cancel", action: task.stop).keyboardShortcut(.cancelAction)
                        .disabled(task.stage == .stopping)
                    Spacer()
                    if task.redo == nil && task.stage == .working && task.plan?.interruptPending != true {
                        Button("Pause") { task.respond(.pause) }
                    } else if task.redo == nil && (task.stage == .approval || task.stage == .question) {
                        let id = task.promptID
                        Button("Pause") { task.respond(.pause, prompt: id) }
                    }
                    if task.stage == .approval {
                        let id = task.promptID
                        if task.plan != nil {
                            Button(editing ? "Discard edit" : "Edit") {
                                edit.draft = task.receipts.isEmpty ? task.goal : ""
                                edit.prompt = editing ? nil : id
                            }.disabled(speechPending)
                            Button("Deny") { task.respond(.deny, prompt: id) }
                                .help("Decline this request and discard the remaining steps.")
                        } else { Button("Skip step") { task.respond(.deny, prompt: id) } }
                        if !editing {
                            ApprovalButton(title: task.plan?.review?.kind.button ?? "Approve once") {
                                task.respond(.approve, prompt: id)
                            }.id(id).disabled(listener.holding || (task.plan != nil && !listener.reply.isEmpty))
                        }
                    }
                }
            }.buttonStyle(ActionStyle())
        }.padding(30)
    }

    @ViewBuilder private var responses: some View {
        switch task.stage {
        case .approval:
            if editing {
                let id = task.promptID
                HStack {
                    TextField("New instructions for the remaining work…", text: $edit.draft, axis: .vertical)
                        .lineLimit(1...4).textFieldStyle(.roundedBorder)
                    Button("Replan") { task.respond(.replan, text: edit.draft, prompt: id) }
                        .buttonStyle(ActionStyle(main: true)).disabled(!FlowTask.accepts(edit.draft))
                }.disabled(speechPending)
            }
        case .question:
            let id = task.promptID
            let followup = task.plan == nil && task.options.browser && task.status.hasPrefix("Browser session")
            if let choices = task.plan?.review?.choices, !choices.isEmpty {
                Menu("Choose an option") {
                    ForEach(choices.indices, id: \.self) { index in
                        Button { task.respond(.answer, text: String(index + 1), prompt: id) } label: {
                            Text(verbatim: choices[index])
                        }
                    }
                }.id(id).disabled(speechPending)
            }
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
            }.id(id).disabled(task.plan != nil && speechPending)
        case .working:
            if task.redo == nil && task.plan == nil {
                ReplyBox(hint: "Change the plan…", submit: "Replan", listening: listener.active) { task.respond(.replan, text: $0) }
            } else if task.plan?.binding != nil && task.plan?.interruptPending == false {
                ReplyBox(hint: "Replace the remaining work…", submit: "Replan", listening: listener.active,
                         allowRecording: false) { task.respond(.replan, text: $0) }
                    .disabled(speechPending)
            }
        case .paused:
            if task.options.applications {
                Text("Resume to review the remaining apps, or replace them with a new Open command.")
                    .foregroundStyle(Color.muted)
            } else if task.plan != nil && task.options.browser {
                Text("Flow will recheck the same tab and document. Resume to review the remaining actions again, or replace those steps.")
                    .foregroundStyle(Color.muted)
            } else {
                Text(task.plan == nil
                     ? "You can take over now. Check the window before resuming or replace the remaining plan."
                     : "Check the target. Resume to review the remaining work again, or enter new instructions for just those steps.")
                    .foregroundStyle(Color.muted)
            }
            ReplyBox(hint: "New instructions or commands…", submit: "Replan & resume",
                     whenEmpty: "Resume", listening: listener.active) { task.respond(.resume, text: $0) }
                .disabled(listener.holding || (task.plan != nil && !listener.reply.isEmpty))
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
    var allowRecording = true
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
                    if allowRecording {
                        Button { voice.recordReply(autoFinish: TaskOptions.plansEnabled) } label: {
                            Label(TaskOptions.plansEnabled ? "Speak" : "Record", systemImage: "mic.fill")
                        }.disabled(listening)
                    }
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
                        Button(TaskOptions.plansEnabled ? "Finish now" : "Finish recording", action: voice.finish)
                            .buttonStyle(ActionStyle(main: !TaskOptions.plansEnabled))
                    }
                }
            }.buttonStyle(ActionStyle())
        }.padding(14).overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.hairline))
            .onDisappear { voice.shutdown() }
    }
}
