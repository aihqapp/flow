import SwiftUI

struct Sidebar: View {
    @ObservedObject var model: VoiceModel

    @Binding var showing: Bool
    @ObservedObject var listener: ContinuousListener
    private final class ChatList: ObservableObject {
        @Published var search = ""
        @Published var pendingDelete: VoiceModel.ChatDeletion?
    }
    @StateObject private var chats = ChatList()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if model.mode == .computer && model.options.usesPlan && model.computerMode == .tasks
                && (model.canCompose || model.task != nil) && (model.idle || model.phase == .task) {
                if !listener.active {
                    Button {
                        showing = false
                        listener.start(model)
                    } label: {
                        Label("Listen continuously", systemImage: "mic")
                    }
                    Text("Flow prepares a new plan when you pause. The mic stays on. Speaking can pause a task and never approves a step.")
                        .font(.callout).foregroundStyle(Color.muted).padding(.top, 6)
                } else {
                    Text("Use the microphone controls above your task to pause or stop listening.")
                        .font(.callout).foregroundStyle(Color.muted)
                }
                Divider().padding(.vertical, 12)
            }
            Group {
                if model.mode == .ask {
                    conversations
                } else {
                    // Keep the editor and its error feedback mounted during Keychain access.
                    if model.options.usesPlan && model.phase == .idle { taskOptions }
                    row("Task history", icon: "clock.arrow.circlepath", selected: false) {
                        showing = false; model.showTaskHistory = true
                    }.help("Search tasks and configure local storage")
                    Text("Mac window actions").font(.caption).foregroundStyle(Color.muted)
                    HStack(spacing: 16) {
                        Button { showing = false; model.undoLast(redo: false) } label: {
                            Label("Undo last", systemImage: "arrow.uturn.backward")
                        }.help(model.options.usesPlan
                               ? "Review the last reversible Mac window action."
                               : "Review the last reversible native action. Browser undo stays in its session.")
                        Button { showing = false; model.undoLast(redo: true) } label: {
                            Label("Redo", systemImage: "arrow.uturn.forward")
                        }
                    }.buttonStyle(.plain).font(.system(size: 13, weight: .medium)).foregroundStyle(Color.violet)
                        .padding(.vertical, 13).disabled(model.controller == nil)
                    if !model.options.usesPlan {
                        Text("HOW TO TRY IT").font(.system(size: 10.5, weight: .semibold)).tracking(0.8)
                            .foregroundStyle(Color.muted).padding(.horizontal, 10).padding(.bottom, 14)
                        ForEach(steps.indices, id: \.self) { i in
                            HStack(alignment: .top, spacing: 9) {
                                Text("\(i + 1)").font(.system(size: 11, weight: .semibold))
                                    .frame(width: 18, height: 18).background(Color.wash, in: Circle()).foregroundStyle(Color.violet)
                                Text(steps[i]).font(.system(size: 13)).fixedSize(horizontal: false, vertical: true)
                            }.padding(.horizontal, 8).padding(.bottom, 13)
                        }
                    }
                }
            }.disabled(!model.idle || model.connecting || model.loading)
            Spacer(minLength: 14)
            if !model.watches.isEmpty {
                Button { showing = false; model.showWatches = true } label: {
                    HStack {
                        Label("Watches", systemImage: model.matchedCount > 0 ? "bell.badge.fill" : "bell")
                        Spacer()
                        Text(model.matchedCount > 0 ? "\(model.matchedCount) found" : "\(model.watches.count)")
                            .font(.caption.weight(.medium))
                    }.foregroundStyle(Color.violet).padding(10)
                        .background(Color.wash, in: RoundedRectangle(cornerRadius: 10))
                }.buttonStyle(.plain).padding(.bottom, 12)
            }
            HStack(spacing: 10) {
                Circle().fill(model.hexVersion == nil ? Color.orange : .green).frame(width: 8, height: 8)
                VStack(alignment: .leading, spacing: 3) {
                    Text(model.hexVersion == nil ? (model.checking ? "Checking voice" : "Voice unavailable") : "Voice ready")
                        .font(.system(size: 13, weight: .medium))
                    Text(model.hexVersion.map { "Hex " + $0 } ?? "Check dictation settings")
                        .font(.system(size: 11.5)).foregroundStyle(Color.muted)
                }
                Spacer()
                Button(action: model.checkHex) { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.plain).foregroundStyle(Color.muted).disabled(model.checking)
                    .help("Check voice again").accessibilityLabel("Check voice again")
            }.padding(.horizontal, 10).padding(.bottom, 23)
        }.padding(.top, 20).padding(.horizontal, 14).frame(maxHeight: .infinity).background(Color.rail)
    }

    private var taskOptions: some View {
        VStack(alignment: .leading, spacing: 12) {
            PlanOptions(model: model)
#if FLOW_COMPUTER_PLANS
            if model.computerMode != .buttons {
                Divider()
                PlannedAISettings(model: model)
            }
#endif
            Divider()
            if model.options.browser {
                BrowserHelp(usesPlan: true)
            } else {
                if model.ready && model.computerMode == .tasks {
                    HStack {
                        Button("Show controls") { showing = false; model.listControls() }
                        if model.watches.isEmpty {
                            Button("Watch") { showing = false; model.showWatches = true }
                        }
                        Menu("Examples") {
                            ForEach(examples, id: \.self) { example in
                                Button(example) { showing = false; model.draft = example }
                            }
                        }.fixedSize().disabled(!model.text.isEmpty || listener.holding)
                    }
                }
                Toggle("Button commands only", isOn: Binding(
                    get: { model.computerMode == .buttons },
                    set: { model.selectSurface($0 ? .buttons : .tasks) }))
                    .toggleStyle(.checkbox).disabled(listener.active || !model.text.isEmpty)
                    .help("Stop listening and clear your draft before changing command modes.")
                Button("Permissions") { showing = false; model.showController = true }
            }
            Divider()
        }.font(.callout).padding(.bottom, 6)
    }

    private var examples: [String] {
        ["Click Blue, then click Green", "Click this", "Select Notifications within Settings",
         "Check whether Banner alerts is on", "Wait for Blue", "Read Status",
         "Select tool Rectangle within Drawing", "Draw a square"]
    }

    private var matchingNames: [String] {
        let query = chats.search.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return model.names }
        return model.names.filter { name in
            model.title(name).localizedStandardContains(query)
                || model.providerLabel(for: name).localizedStandardContains(query)
                || model.chatDate(name).localizedStandardContains(query)
                || name.localizedStandardContains(query)
        }
    }

    private var conversations: some View {
        let names = matchingNames
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Text("Conversations").font(.system(size: 17, weight: .semibold))
                Spacer()
                if let project = model.project {
                    Button { model.selectProject(project) } label: {
                        Label("Refresh conversations", systemImage: "arrow.clockwise")
                            .labelStyle(.iconOnly).frame(width: 24, height: 24)
                    }.buttonStyle(.plain).foregroundStyle(Color.muted).help("Refresh conversations")
                }
                Button { showing = false; model.openChat(nil) } label: {
                    Label("New", systemImage: "square.and.pencil")
                        .font(.system(size: 13, weight: .medium))
                }.keyboardShortcut("n").disabled(model.project == nil)
                    .help("New conversation").accessibilityLabel("New conversation")
            }.padding(.horizontal, 6)
            if model.names.isEmpty {
                Text(model.project == nil ? "Choose a project to see its conversations." : "Saved conversations for this project will appear here.")
                    .font(.system(size: 13)).lineSpacing(3).foregroundStyle(Color.muted)
                    .padding(.horizontal, 6).fixedSize(horizontal: false, vertical: true)
            } else {
                HStack(spacing: 7) {
                    Image(systemName: "magnifyingglass").foregroundStyle(Color.muted).accessibilityHidden(true)
                    TextField("Search conversations", text: $chats.search).textFieldStyle(.plain)
                    if !chats.search.isEmpty {
                        Button { chats.search = "" } label: {
                            Label("Clear search", systemImage: "xmark.circle.fill").labelStyle(.iconOnly)
                        }.buttonStyle(.plain).foregroundStyle(Color.muted)
                    }
                }.font(.system(size: 13)).padding(.horizontal, 10).frame(height: 32)
                    .background(Color.paper, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).stroke(Color.hairline))
                if names.isEmpty {
                    Text("No matching conversations").foregroundStyle(Color.muted).padding(.horizontal, 6)
                } else {
                    ScrollViewReader { scroll in
                        ScrollView {
                            LazyVStack(spacing: 3) {
                                ForEach(names, id: \.self) { name in
                                    conversationRow(name)
                                }
                            }
                        }.onAppear {
                            if let selected = model.conversation { scroll.scrollTo(selected) }
                        }
                    }
                }
            }
        }.lineLimit(nil)
            .alert("Delete conversation from Flow?", isPresented: Binding(
                get: { chats.pendingDelete != nil },
                set: { if !$0 { chats.pendingDelete = nil } }
            ), presenting: chats.pendingDelete) { selection in
                Button("Cancel", role: .cancel) {}
                Button("Delete from Flow", role: .destructive) {
                    showing = false
                    model.deleteChat(selection)
                }
            } message: { selection in
                if selection.local {
                    Text("This deletes “\(selection.label)” and any unsent draft from this Mac. Your provider may keep its own history.")
                } else {
                    Text("This removes “\(selection.label)” and any unsent draft from Flow on this Mac. Codex keeps the original session.")
                }
            }
    }

    private func conversationRow(_ name: String) -> some View {
        let selected = model.conversation == name
        let title = model.title(name)
        let date = model.chatDate(name)
        return HStack(spacing: 6) {
            Button { showing = false; model.openChat(name) } label: {
                HStack(spacing: 10) {
                    Image(systemName: selected ? "checkmark.circle.fill" : "bubble.left")
                        .font(.system(size: 14)).frame(width: 17).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(verbatim: title).font(.system(size: 13, weight: selected ? .semibold : .medium))
                            .lineLimit(1).truncationMode(.tail)
                        HStack(spacing: 5) {
                            Text(model.providerLabel(for: name))
                            if !date.isEmpty && date != title {
                                Text("·")
                                Text(date)
                            }
                        }.font(.system(size: 11.5)).foregroundStyle(Color.muted).lineLimit(1)
                    }.frame(maxWidth: .infinity, alignment: .leading)
                }.frame(height: 52).contentShape(Rectangle())
                    .foregroundStyle(selected ? Color.violet : Color.ink)
            }.buttonStyle(.plain).help(title).accessibilityAddTraits(selected ? .isSelected : [])
            Button { chats.pendingDelete = model.deletion(for: name) } label: {
                Image(systemName: "trash").font(.system(size: 12)).frame(width: 26, height: 30)
                    .contentShape(Rectangle())
            }.buttonStyle(.plain).foregroundStyle(Color.muted)
                .disabled(model.voiceChat && model.speakingID != nil)
                .help(model.voiceChat && model.speakingID != nil ? "End voice chat before deleting" : "Delete from Flow…")
                .accessibilityLabel("Delete \(title) from Flow")
                .accessibilityHint(date == title ? "" : date)
        }.padding(.leading, 10).padding(.trailing, 6)
            .background(selected ? Color.wash : .clear, in: RoundedRectangle(cornerRadius: 10))
    }

    private var steps: [String] {
        if model.options.browser { return ["Open a temporary browser session.", "Review a command or use the browser examples.", "Use Undo last before Finish. Browser undo ends with the session."] }
        return model.computerMode == .tasks
            ? ["Choose one app or open Flow Practice.", "Record a command or pick an example.", "Review the app and planner.", "Approve one step at a time. Pause to change the plan."]
            : ["Open Flow Practice.", "Say “Click Blue, then click Green.”", "Review each press."]
    }

    private func row(_ title: String, icon: String, selected: Bool, compact: Bool = false,
                     perform: @escaping () -> Void) -> some View {
        Button(action: perform) {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.system(size: compact ? 13 : 16)).frame(width: 19)
                Text(title).lineLimit(1).truncationMode(.middle)
                    .font(.system(size: compact ? 12.5 : 14, weight: selected ? .semibold : .medium))
                Spacer(minLength: 0)
            }.padding(.horizontal, 10).frame(height: compact ? 34 : 40)
                .foregroundStyle(selected ? Color.violet : Color.ink)
                .background(selected ? Color.wash : .clear, in: RoundedRectangle(cornerRadius: 10))
                .contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityAddTraits(selected ? .isSelected : [])
    }
}
