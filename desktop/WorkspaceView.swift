import SwiftUI

struct WorkspaceView: View {
    @ObservedObject var model: VoiceModel

    var body: some View {
        HStack(spacing: 0) {
            Sidebar(model: model).frame(width: 218)
            Rectangle().fill(Color.hairline).frame(width: 1)
            VStack(spacing: 0) {
                header
                Rectangle().fill(Color.hairline).frame(height: 1)
                if model.mode == .ask { askContent } else { computerContent }
                if !model.error.isEmpty {
                    HStack(alignment: .top) {
                        Image(systemName: "exclamationmark.circle.fill").foregroundStyle(.orange)
                        Text(model.error).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                        Spacer()
                        Button { model.error = "" } label: { Image(systemName: "xmark") }
                            .buttonStyle(.plain).accessibilityLabel("Dismiss")
                    }.font(.system(size: 13)).padding(.horizontal, 32).padding(.vertical, 10)
                }
                if ![.reviewing, .paused, .task].contains(model.phase) {
                    Composer(model: model).padding(.horizontal, 28).padding(.bottom, 19)
                }
            }.background(Color.paper)
        }
        .frame(minWidth: 834, minHeight: 590)
        .foregroundStyle(Color.ink).tint(Color.violet).ignoresSafeArea()
        .sheet(isPresented: $model.showController) { ControllerSheet(model: model) }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            if model.idle {
                model.checkHex()
                if model.mode == .computer { model.targets.refresh() }
            }
        }
    }

    private var header: some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(model.mode.rawValue).font(.system(size: 19, weight: .semibold)).foregroundStyle(Color.ink)
                if model.mode == .ask {
                    Text(model.project.map { ($0.path as NSString).abbreviatingWithTildeInPath } ?? "No project selected")
                        .help(model.project?.path ?? "Choose a Git checkout")
                } else {
                    Text(verbatim: model.computerMode == .tasks ? "Across apps  ·  Original Flow" : model.target.map { "\($0.name)  ·  PID \($0.id)" } ?? "No app selected")
                }
            }.lineLimit(1).truncationMode(.middle).font(.system(size: 12)).foregroundStyle(Color.muted)
            Spacer(minLength: 10)
            if model.mode == .ask {
                if model.loading { ProgressView().controlSize(.small) }
                if model.project != nil {
                    Button(action: chooseProject) {
                        Label("Change project", systemImage: "folder")
                    }.buttonStyle(ActionStyle()).disabled(!model.idle || model.loading)
                }
            } else {
                Picker("Control mode", selection: Binding(get: { model.computerMode }, set: model.selectComputerMode)) {
                    ForEach(ComputerMode.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }.labelsHidden().pickerStyle(.segmented).fixedSize().disabled(!model.idle || model.connecting)
                if model.computerMode == .tasks {
                    Button(action: chooseEngine) { Image(systemName: "folder") }
                        .buttonStyle(ActionStyle()).disabled(!model.idle).help("Select original Flow checkout")
                        .accessibilityLabel("Select original Flow checkout")
                } else {
                    controllerButton
                }
            }
        }.padding(.horizontal, 28).padding(.top, 18).frame(height: 86)
    }

    private var controllerButton: some View {
        Button { model.showController = true } label: {
            Label(model.controller == nil ? "Controller" : "Connected",
                  systemImage: model.controller == nil ? "gearshape" : "checkmark.shield")
        }.buttonStyle(ActionStyle()).disabled(!model.idle || model.connecting)
    }

    private func chooseEngine() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.message = "Choose the original Flow checkout you trust, including its .venv. Flow will run its code when you start a task."
        panel.prompt = "Select Flow"
        panel.directoryURL = model.engineSuggestion
        if panel.runModal() == .OK, let folder = panel.url { model.selectEngine(folder) }
    }

    private func chooseProject() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.message = "Select a trusted Git project or a folder inside it."
        panel.prompt = "Choose project"
        panel.directoryURL = model.project
        if panel.runModal() == .OK, let folder = panel.url { model.selectProject(folder) }
    }

    @ViewBuilder private var askContent: some View {
        if model.project == nil {
            Intro(title: "Ask about your project",
                  caption: "Choose a Git project, then ask a question by voice. Codex can read its files, instructions and skills.") {
                Button(action: chooseProject) {
                    Label("Choose project", systemImage: "folder.badge.plus")
                }.buttonStyle(ActionStyle(main: true)).disabled(model.loading)
            }
        } else if model.phase == .restoring {
            Spacer()
            Text("Reading the local Codex transcript…").foregroundStyle(Color.muted)
            Spacer()
        } else if model.historyUnavailable {
            Intro(title: "Conversation unavailable",
                  caption: "Check the Codex session and project, then refresh. Your draft is still here.") {
                Button("Refresh conversations") {
                    if let project = model.project { model.selectProject(project) }
                }.buttonStyle(ActionStyle(main: true)).disabled(model.loading)
            }
        } else if model.turns.isEmpty {
            Intro(title: "What would you like to know?",
                  caption: "Record a question or start with a suggestion. You can edit your words before sending.") {
                Button("How does this project work?") { model.draft = "How does this project work?" }
                Button("What changed recently?") { model.draft = "What changed recently?" }
            }.buttonStyle(ActionStyle()).disabled(!model.idle || !model.text.isEmpty)
        } else {
            ConversationView(model: model)
        }
    }

    @ViewBuilder private var computerContent: some View {
        if model.computerMode == .tasks {
            if let task = model.task {
                TaskView(task: task, dismiss: model.dismissTask)
            } else if let engine = model.engine {
                Intro(title: "What should Flow do?",
                      caption: "Describe the full task. Flow can plan, act across apps and ask you for input.") {
                    Label((engine.root.path as NSString).abbreviatingWithTildeInPath, systemImage: "folder")
                        .lineLimit(1).truncationMode(.middle).foregroundStyle(Color.muted)
                }
            } else {
                Intro(title: "Work across apps",
                      caption: "Use your original Flow checkout and its Computer Use models and controllers. Choose a folder whose code you trust.") {
                    Button(action: chooseEngine) {
                        Label("Choose original Flow", systemImage: "folder")
                    }.buttonStyle(ActionStyle(main: true))
                }
            }
        } else if model.phase == .reviewing || model.phase == .paused {
            SequenceView(model: model, id: model.reviewID).id(model.reviewID)
        } else if model.controller == nil {
            Intro(title: "Control a Mac app by voice",
                  caption: "Connect your Flow controller to press a sequence of named buttons. Review the target before each press.") {
                Button { model.showController = true } label: {
                    Label(model.connecting ? "Connecting…" : "Connect controller", systemImage: "link")
                }.buttonStyle(ActionStyle(main: true)).disabled(model.connecting)
            }
        } else {
            Intro(title: model.target == nil ? "Choose a target" : (model.result.isEmpty ? "Which buttons should I press?" : "Sequence ended"),
                  caption: computerCaption) {
                Button(action: model.practice) {
                    Label("Open practice window", systemImage: "target")
                }.buttonStyle(ActionStyle(main: model.target == nil))
                TargetMenu(model: model, targets: model.targets)
            }.disabled(!model.idle)
        }
    }

    private var computerCaption: String {
        guard let target = model.target else {
            return "Try a harmless button in Flow Practice, or select a running app with one visible window."
        }
        if !model.result.isEmpty {
            return model.result + (target.isPractice ? " Check the counter in Flow Practice." : " Check the target app for the result.")
        }
        return target.isPractice ? "Say “Click Blue, then click Green.” Review each press and check the order in Flow Practice."
            : "Say “Press” followed by the exact button name in \(target.name). Use “then” between actions."
    }
}

private struct TargetMenu: View {
    @ObservedObject var model: VoiceModel
    @ObservedObject var targets: Targets
    var body: some View {
        Menu {
            ForEach(targets.apps) { app in
                Button { model.selectTarget(app) } label: {
                    Text("\(app.name)  ·  \(app.id)")
                }
            }
            Divider()
            Button("Refresh apps", action: targets.refresh)
        } label: {
            Label("Choose app", systemImage: "macwindow")
        }.menuStyle(.borderlessButton).fixedSize()
        .padding(.horizontal, 14).frame(height: 36)
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.hairline).allowsHitTesting(false))
    }
}

private struct ControllerSheet: View {
    @ObservedObject var model: VoiceModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Connect a trusted controller").font(.title2.weight(.semibold))
            Text("Flow will run this program with your Mac permissions. Only choose a copy of flow-noca-ctrl that you trust. It needs Accessibility access.")
                .foregroundStyle(Color.muted).lineSpacing(4).fixedSize(horizontal: false, vertical: true)
            Text(model.choice?.path ?? "No controller found. Choose your installed executable.")
                .font(.system(size: 12, design: .monospaced)).textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                .padding(14).background(Color.rail, in: RoundedRectangle(cornerRadius: 10))
            HStack {
                Button("Browse…") {
                    let panel = NSOpenPanel()
                    panel.treatsFilePackagesAsDirectories = true
                    panel.directoryURL = model.choice?.deletingLastPathComponent()
                    if panel.runModal() == .OK { model.choice = panel.url }
                }
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Connect") {
                    if let chosen = model.choice { dismiss(); model.connect(chosen) }
                }.buttonStyle(ActionStyle(main: true)).disabled(model.choice == nil)
            }.buttonStyle(ActionStyle())
        }.onAppear { if let url = model.controller { model.choice = url } }
        .padding(24).frame(width: 460).background(Color.paper)
    }
}

private struct ConversationView: View {
    @ObservedObject var model: VoiceModel
    var body: some View {
        ScrollViewReader { reader in
            HStack {
                Text("\(model.turns.count) " + (model.turns.count == 1 ? "turn" : "turns"))
                Spacer()
                Button("First") { if let id = model.turns.first?.id { reader.scrollTo(id, anchor: .top) } }
                Button("Latest") { if let id = model.turns.last?.id { reader.scrollTo(id, anchor: .top) } }
            }.buttonStyle(.plain).font(.system(size: 12, weight: .medium))
                .foregroundStyle(Color.muted).padding(.horizontal, 32).padding(.top, 12)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 22) {
                    ForEach(model.turns) { turn in
                        Text(verbatim: turn.question).padding(.horizontal, 16).padding(.vertical, 11)
                            .background(Color.wash, in: RoundedRectangle(cornerRadius: 16))
                            .frame(maxWidth: .infinity, alignment: .trailing)
                            .padding(.leading, 44).id(turn.id)
                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                Label("Codex", systemImage: "sparkles").foregroundStyle(Color.violet)
                                Spacer()
                                Button {
                                    NSPasteboard.general.clearContents()
                                    NSPasteboard.general.setString(turn.answer, forType: .string)
                                } label: { Image(systemName: "doc.on.doc") }
                                .buttonStyle(.plain).help("Copy answer").accessibilityLabel("Copy answer")
                            }.font(.system(size: 13, weight: .semibold))
                            Text(verbatim: turn.answer).lineSpacing(5).fixedSize(horizontal: false, vertical: true)
                                .accessibilityLabel(Text(verbatim: turn.answer))
                        }
                    }
                }.font(.system(size: 15)).textSelection(.enabled)
                    .padding(.horizontal, 32).padding(.vertical, 23)
            }
            .onChange(of: model.turns.last?.id, initial: true) {
                if let id = model.turns.last?.id { reader.scrollTo(id, anchor: .top) }
            }
        }.padding(.bottom, 12)
    }
}
