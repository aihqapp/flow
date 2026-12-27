import SwiftUI

struct WorkspaceView: View {
    @ObservedObject var model: VoiceModel
    @ObservedObject var listener: ContinuousListener

    var body: some View {
        VStack(spacing: 0) {
            header
            Rectangle().fill(Color.hairline).frame(height: 1)
            if model.mode == .computer && model.computerMode == .tasks {
                ContinuousBar(listener: listener, model: model)
                Divider()
            }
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
                Composer(model: model, listening: listener.active, holding: listener.holding).padding(.horizontal, 28).padding(.bottom, 19)
            }
        }.background(Color.paper)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onChange(of: model.mode) { model.showingTools = false }
        .foregroundStyle(Color.ink).tint(Color.violet).ignoresSafeArea()
        .sheet(isPresented: $model.showTaskHistory) {
            TaskHistoryView(executable: model.flowExecutable, replay: model.replayTask)
        }
        .onChange(of: model.surface) { listener.stop(); listener.reply = "" }
        .onChange(of: model.showTaskHistory) { if model.showTaskHistory { listener.stop() } }
        .onDisappear { listener.stop() }
        .sheet(isPresented: $model.showController) { ControllerSheet(model: model) }
        .sheet(isPresented: $model.showWatches) { WatchSheet(model: model) }
        .onChange(of: model.matchedCount) {
            NSApp.dockTile.badgeLabel = model.matchedCount == 0 ? nil : String(model.matchedCount)
        }
        .sheet(isPresented: $model.showControls) { ControlSheet(model: model) }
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
                Button { model.showingTools.toggle() } label: {
                    Label(model.mode == .ask ? "Conversations" : "Task tools", systemImage: model.mode == .ask ? "bubble.left.and.bubble.right" : "clock.arrow.circlepath")
                        .font(.system(size: 13, weight: .medium))
                }
                .buttonStyle(.plain)
                .popover(isPresented: $model.showingTools, arrowEdge: .bottom) {
                    Sidebar(model: model, showing: $model.showingTools).frame(width: 284, height: 500)
                }
                if model.mode == .ask {
                    Text(model.project.map { ($0.path as NSString).abbreviatingWithTildeInPath } ?? "No project selected")
                        .help(model.project?.path ?? "Choose a Git checkout")
                } else if model.options.browser {
                    Text("Private browser session")
                } else {
                    Text(verbatim: model.target.map { "\($0.name)  ·  PID \($0.id)" } ?? "No app selected")
                }
            }.lineLimit(1).truncationMode(.middle).font(.system(size: 12)).foregroundStyle(Color.muted)
            Spacer(minLength: 6)
            if model.mode == .ask {
                if model.loading { ProgressView().controlSize(.small) }
                if model.project != nil {
                    Button(action: chooseProject) {
                        Label("Change project", systemImage: "folder")
                    }.buttonStyle(ActionStyle()).disabled(!model.idle || model.loading)
                }
            } else {
                Picker("Control mode", selection: Binding(get: { model.surface }, set: model.selectSurface)) {
                    ForEach(VoiceModel.Surface.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                }.labelsHidden().pickerStyle(.segmented).fixedSize().disabled(!model.idle || model.connecting)
                if !model.options.browser { controllerButton }
            }
        }.padding(.horizontal, 20).frame(height: 66)
    }

    private var controllerButton: some View {
        Button { model.showController = true } label: {
            Label(model.controller == nil ? "Controller" : "Connected",
                  systemImage: model.controller == nil ? "gearshape" : "checkmark.shield")
        }.buttonStyle(ActionStyle()).disabled(!model.idle || model.connecting)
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
        if let task = model.task {
            TaskView(task: task, dismiss: model.dismissTask, listener: listener)
        } else if model.phase == .reviewing || model.phase == .paused {
            SequenceView(model: model, id: model.reviewID).id(model.reviewID)
        } else if model.options.browser {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Label("Browse with Flow", systemImage: "globe").font(.title2.bold())
                    Text("Use a temporary browser profile. Start with a URL, then ask Flow to find text, follow a link or fill a form.")
                        .foregroundStyle(Color.muted)
                    HStack {
                        Button("Open a blank tab") { model.draft = "New tab" }
                            .disabled(!model.text.isEmpty)
                        Button { model.showPlanner = true } label: {
                            Label("Planner · " + model.options.planner.rawValue, systemImage: "slider.horizontal.3")
                        }.popover(isPresented: $model.showPlanner) { PlannerSettings(options: $model.options) }
                    }.buttonStyle(ActionStyle())
                    BrowserHelp()
                }.frame(maxWidth: .infinity, alignment:.leading).padding(28)
            }.disabled(!model.idle)
        } else if model.controller == nil {
            Intro(title: model.connecting ? "Checking access…" : "Allow Accessibility access",
                  caption: "Flow Voice uses its built-in controller to read and operate the window you choose.") {
                Button { model.showController = true } label: {
                    Label("Permissions", systemImage: "lock.shield")
                }.buttonStyle(ActionStyle())
                Button("Check again", action: model.connect).buttonStyle(ActionStyle(main: true))
            }.disabled(model.connecting)
        } else if model.computerMode == .tasks && model.target != nil {
            TaskSetup(model: model).disabled(!model.idle)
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
            return "Try a command in Flow Practice, or choose a running app with one visible window."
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

private struct TaskSetup: View {
    @ObservedObject var model: VoiceModel

    private let examples = ["Click Blue, then click Green", "Set Note to hello", "Type hello", "Press Command+Z", "Scroll down",
                            "Wait for Blue", "Watch for Blue then click Green", "Read window", "Undo"]

    var body: some View {
        VStack(spacing: 16) {
            Spacer(minLength: 0)
            Text("What should Flow do?").font(.system(size: 27, weight: .semibold, design: .rounded))
            HStack(spacing: 12) {
                TargetMenu(model: model, targets: model.targets)
                if model.target?.isPractice != true {
                    Button("Open practice window", action: model.practice).buttonStyle(ActionStyle())
                }
                Button(action: model.listControls) {
                    Label("Show controls", systemImage: "list.number")
                }.buttonStyle(ActionStyle())
            }
            HStack(spacing: 14) {
                Menu("Examples") {
                    ForEach(examples, id: \.self) { command in
                        Button(command) { model.draft = command }
                    }
                }.fixedSize().disabled(!model.text.isEmpty)
                Button { model.showWatches = true } label: {
                    Label("Watch", systemImage: "bell")
                }.buttonStyle(ActionStyle()).help("Watch this window in the background")
                Button { model.showPlanner = true } label: {
                    Label("Planner · " + model.options.planner.rawValue, systemImage: "slider.horizontal.3")
                }.buttonStyle(ActionStyle()).help("Planner and permissions")
                    .popover(isPresented: $model.showPlanner) { PlannerSettings(options: $model.options) }
            }
            HStack {
                Label(model.options.allowSwitch ? "App switching on approval" : "One window",
                      systemImage: model.options.allowSwitch ? "macwindow.on.rectangle" : "lock")
                Text("·")
                Text(model.options.capturesWindow ? "Screenshots on" : "Screenshots off")
            }.font(.system(size: 13)).foregroundStyle(Color.muted)
            Spacer(minLength: 0)
        }.frame(maxWidth: .infinity)
    }
}

private struct PlannerSettings: View {
    @Binding var options: TaskOptions
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Planner and permissions").font(.headline)
            Picker("Planner", selection: $options.planner) {
                ForEach(TaskOptions.Planner.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }.pickerStyle(.segmented).labelsHidden()
                .onChange(of: options.planner) { options.vision = false }
            if options.planner == .offline {
                Text("Use commands such as “Click Blue” or “Scroll down” without sharing window content with a model.")
            } else {
                if options.planner == .local {
                    TextField("Port and model, e.g. 1234/my-model", text: $options.localModel)
                        .textFieldStyle(.roundedBorder)
                }
                Text("This model can receive the task, replies and window content. Only choose a provider you trust.")
                if !options.browser { Toggle("Include window screenshots", isOn: $options.vision) }
            }
            if !options.browser {
                Divider()
                Toggle("Allow switching apps after approval", isOn: $options.allowSwitch)
                Text("Use “Focus” followed by the running app’s name to request a switch.")
                    .foregroundStyle(Color.muted)
            }
            HStack { Spacer(); Button("Done") { dismiss() }.buttonStyle(ActionStyle(main: true)) }
        }.frame(width: 340).fixedSize(horizontal: false, vertical: true).padding(20)
    }
}

private struct ControlSheet: View {
    @ObservedObject var model: VoiceModel
    @Environment(\.dismiss) private var dismiss
    @StateObject private var badges = ControlBadges()

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Controls in " + (model.target?.name ?? "this window")).font(.title2.weight(.semibold))
            Text("Choose a control to add a click to your draft. Check the name again before approving.")
                .foregroundStyle(Color.muted)
            List(model.controls, id: \.ref) { control in
                Button { model.draftControl(control) } label: {
                    HStack {
                        Text(verbatim: control.ref).monospaced().foregroundStyle(Color.violet)
                        Text(verbatim: control.name).lineLimit(2)
                        Spacer()
                        Text(verbatim: control.role).foregroundStyle(Color.muted)
                    }.padding(.vertical, 6).contentShape(Rectangle())
                }.buttonStyle(.plain)
            }
            HStack { Spacer(); Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction) }
        }.padding(24).frame(width: 490, height: 420)
            .task {
                guard let target = model.target, model.targets.isCurrent(target) else { return }
                badges.show(model.controls)
                defer { badges.hide() }
                for _ in 0..<48 {
                    do { try await Task.sleep(for: .milliseconds(250)) } catch { return }
                    guard model.showControls, model.target == target, model.targets.isCurrent(target) else {
                        dismiss()
                        return
                    }
                }
            }
            .onDisappear { badges.hide() }
    }
}

private struct ControllerSheet: View {
    @ObservedObject var model: VoiceModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Computer Use permissions").font(.title2.weight(.semibold))
            Text("Enable Flow Voice in System Settings under Privacy & Security → Accessibility. If prompted, allow its bundled flow-control helper. Then check again.")
            Link("Open Accessibility settings", destination: URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!)
            Text("Screen Recording is only needed to include window screenshots in model requests.")
            Link("Open Screen Recording settings", destination: URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")!)
            HStack {
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Check again") {
                    dismiss()
                    model.connect()
                }.buttonStyle(ActionStyle(main: true))
            }.buttonStyle(ActionStyle())
        }.lineSpacing(3).padding(24).frame(width: 460).background(Color.paper)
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
