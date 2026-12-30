import SwiftUI

struct WorkspaceView: View {
    @ObservedObject var model: VoiceModel
    @ObservedObject var listener: ContinuousListener

    private final class EditorChoice: ObservableObject { @Published var reviewed = false }
    @StateObject private var editor = EditorChoice()
    private var planning: Bool { model.mode == .computer && model.options.usesPlan }
    private var desktopEntry: Bool {
        planning && model.computerMode == .tasks &&
            (model.conversationActive || (!editor.reviewed && model.idle && model.task == nil && model.text.isEmpty &&
             !listener.active && listener.reply.isEmpty && !model.needsTarget))
    }
    private var showListening: Bool {
        !model.conversationActive && model.mode == .computer && model.computerMode == .tasks &&
            (!planning || listener.active || !listener.error.isEmpty || !listener.reply.isEmpty)
    }

    var body: some View {
        VStack(spacing: 0) {
            header.disabled(model.conversationActive)
            Rectangle().fill(Color.hairline).frame(height: 1)
            if model.mode == .ask && model.grillLab && model.project != nil && !model.historyUnavailable {
                GrillToolbar(model: model)
            }
            if showListening {
                ContinuousBar(listener: listener, model: model)
                Divider()
            }
            if model.mode == .ask { askContent } else { computerContent }
            if !model.error.isEmpty {
                HStack(alignment: .top) {
                    Image(systemName: "exclamationmark.circle.fill").foregroundStyle(.orange)
                    Text(model.error).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    if model.canRetryQuestion {
                        Button("Retry", action: model.retryQuestion).fixedSize()
                            .help("Resend to \(model.askProvider?.label ?? "the same CLI"). Check for changes first.")
                    }
                    Button { model.error = "" } label: { Image(systemName: "xmark") }
                        .buttonStyle(.plain).accessibilityLabel("Dismiss")
                }.font(.system(size: 13)).padding(.horizontal, 32).padding(.vertical, 10)
            }
            if !desktopEntry && ![.reviewing, .paused, .task].contains(model.phase) && (!planning || model.canCompose || !model.idle) {
                Composer(model: model, listening: listener.active, holding: listener.holding).padding(.horizontal, 28).padding(.bottom, 19)
            }
        }.background(Color.paper)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onChange(of: model.mode) { model.showingTools = false; editor.reviewed = false }
        .foregroundStyle(Color.ink).tint(Color.violet).ignoresSafeArea()
        .sheet(isPresented: $model.showTaskHistory) {
            TaskHistoryView(executable: model.flowExecutable, replay: model.replayTask)
        }
        .onChange(of: model.surface) { listener.stop(); listener.reply = "" }
        .onChange(of: model.showTaskHistory) { if model.showTaskHistory { listener.stop() } }
        .onDisappear {
#if FLOW_COMPUTER_PLANS
            if model.conversationActive { FlowWorkspace.shared.stopConversation() }
#endif
            listener.stop()
        }
        .sheet(isPresented: $model.showController) { ControllerSheet(model: model) }
        .sheet(isPresented: $model.showWatches) { WatchSheet(model: model) }
        .onChange(of: model.matchedCount) {
            NSApp.dockTile.badgeLabel = model.matchedCount == 0 ? nil : String(model.matchedCount)
        }
        .sheet(isPresented: $model.showControls) { ControlSheet(model: model) }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.willResignActiveNotification)) { _ in
            model.resignActive()
        }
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
                    if model.mode == .ask {
                        HStack(spacing: 6) {
                            Label("Conversations", systemImage: "bubble.left.and.bubble.right")
                            Text("\(model.names.count)").font(.caption.bold()).monospacedDigit()
                                .padding(.horizontal, 6).padding(.vertical, 2).background(Color.wash, in: Capsule())
                            Image(systemName: "chevron.down").font(.caption2.bold())
                        }.foregroundStyle(Color.violet).font(.system(size: 13, weight: .semibold))
                    } else {
                        Label("Task tools", systemImage: planning ? "slider.horizontal.3" : "clock.arrow.circlepath")
                            .font(.system(size: 13, weight: .medium))
                    }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(model.mode == .ask ? "Conversations" : "Task tools")
                .accessibilityValue(model.mode == .ask ? "\(model.names.count) saved" : "")
                .popover(isPresented: $model.showingTools, arrowEdge: .bottom) {
                    if planning {
                        ScrollView {
                            if model.computerMode == .tasks && model.idle && !listener.active {
                                HStack {
                                    if desktopEntry {
                                        TargetMenu(model: model, targets: model.targets, changing: true,
                                                   pinned: { editor.reviewed = true; model.showingTools = false })
                                            .disabled(model.connecting)
                                    }
                                    Spacer()
                                    Button(editor.reviewed ? "Back to desktop" : "Reviewed task editor") {
                                        editor.reviewed.toggle()
                                        model.showingTools = false
                                    }.buttonStyle(ActionStyle()).disabled(!model.text.isEmpty)
                                }.padding(.horizontal, 16).padding(.top, 12)
                            }
                            Sidebar(model: model, showing: $model.showingTools, listener: listener)
                                .lineLimit(nil)
                        }.frame(width: 396, height: 460).background(Color.rail)
                    } else {
                        Sidebar(model: model, showing: $model.showingTools, listener: listener)
                            .frame(width: model.mode == .ask ? 340 : 284, height: 500)
                    }
                }
                if model.mode == .ask {
                    Text(model.project.map { ($0.path as NSString).abbreviatingWithTildeInPath } ?? "No project selected")
                        .help(model.project?.path ?? "Choose a Git checkout")
                } else if desktopEntry && !model.options.browser && model.target?.isPractice != true {
                    Text("Computer Use")
                } else if model.task?.options.applications == true {
                    Text("Open apps on this Mac")
                } else if model.options.browser {
                    Text("Private browser session")
                } else if planning && model.autoTargets, let task = model.task, task.redo == nil {
                    Text(verbatim: "\(task.target.name)  ·  PID \(task.target.id)")
                } else if planning && model.autoTargets {
                    Text("Automatic app selection")
                } else if planning, let target = model.target, let window = model.options.windowID {
                    Text(verbatim: "\(target.name)  ·  PID \(target.id)  ·  Window #\(window)")
                } else {
                    Text(verbatim: model.target.map { "\($0.name)  ·  PID \($0.id)" } ?? "No app selected")
                }
            }.lineLimit(1).truncationMode(.middle).font(.system(size: 12)).foregroundStyle(Color.muted)
            Spacer(minLength: 6)
            if model.mode == .ask {
                if model.loading { ProgressView().controlSize(.small) }
                if model.project != nil {
                    Button { model.openChat(nil) } label: {
                        Label("New chat", systemImage: "square.and.pencil")
                    }.buttonStyle(ActionStyle()).disabled(!model.idle || model.loading)
                        .help("Start a new conversation with your default CLI")
                }
                Button(action: { flowAIProvider() }) {
                    Label(model.defaultProvider?.label ?? "AI provider", systemImage: "slider.horizontal.3")
                }.buttonStyle(ActionStyle()).disabled(!model.idle)
                    .help("Change the default AI provider for new questions")
                if model.project != nil {
                    Button(action: chooseProject) {
                        Label("Change project", systemImage: "folder")
                    }.buttonStyle(ActionStyle()).disabled(!model.idle || model.loading)
                }
            } else if planning {
                if !desktopEntry && model.idle && !model.needsTarget && (model.computerMode == .tasks || model.ready) {
                    TargetMenu(model: model, targets: model.targets, changing: true)
                        .disabled(listener.active || model.connecting)
                        .help(listener.active ? "Stop the mic before choosing an app." : "Choose a running app, try Practice or open a private browser.")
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
        panel.message = "Choose a Git project or subfolder you trust. Ask uses your CLI’s permissions."
        panel.prompt = "Choose project"
        panel.directoryURL = model.project
        if panel.runModal() == .OK, let folder = panel.url { model.selectProject(folder) }
    }

    @ViewBuilder private var askContent: some View {
        if model.project == nil {
            Intro(title: "Ask about your project",
                  caption: "Choose a Git project you trust. After you send a request, \(model.askProvider?.label ?? "your CLI") can run commands and edit files if allowed.") {
                Button(action: chooseProject) {
                    Label("Choose project", systemImage: "folder.badge.plus")
                }.buttonStyle(ActionStyle(main: true)).disabled(model.loading)
            }
        } else if model.phase == .restoring {
            Spacer()
            Text("Opening conversation…").foregroundStyle(Color.muted)
            Spacer()
        } else if model.historyUnavailable {
            Intro(title: "Conversation unavailable",
                  caption: "Check the saved chat and project, then refresh. Your draft is still here.") {
                Button("Refresh conversations") {
                    if let project = model.project { model.selectProject(project) }
                }.buttonStyle(ActionStyle(main: true)).disabled(model.loading)
            }
        } else if model.turns.isEmpty && model.phase != .asking && model.grilling {
            Intro(title: "What idea should we explore?",
                  caption: "Describe your idea by voice or text. You’ll get one question at a time, then a plan to review.") {
                Button("Try a project setup example") {
                    model.draft = "I want to make this project easier for a new contributor to set up."
                }
            }.buttonStyle(ActionStyle()).disabled(!model.idle || !model.text.isEmpty)
        } else if model.turns.isEmpty && model.phase != .asking {
            Intro(title: "What would you like to do?",
                  caption: "Ask a question or request a change by voice or text. Review your draft before sending.") {
                Button("How does this project work?") { model.draft = "How does this project work?" }
                Button("What changed recently?") { model.draft = "What changed recently?" }
            }.buttonStyle(ActionStyle()).disabled(!model.idle || !model.text.isEmpty)
        } else {
            ConversationView(model: model)
        }
    }

    @ViewBuilder private var computerContent: some View {
        if desktopEntry {
#if FLOW_COMPUTER_PLANS
            ComputerConversationEntry(model: model)
#endif
        } else {
            taskContent
        }
    }

    @ViewBuilder private var taskContent: some View {
        if let task = model.task {
            TaskView(task: task, model: model, dismiss: model.dismissTask, listener: listener)
        } else if model.phase == .reviewing || model.phase == .paused {
            SequenceView(model: model, id: model.reviewID).id(model.reviewID)
        } else if planning && model.canCompose {
            PlannedDraft(model: model, listener: listener)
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
                            Label("Planner · " + model.options.plannerLabel, systemImage: "slider.horizontal.3")
                        }.popover(isPresented: $model.showPlanner) { PlannerSettings(options: $model.options) }
                    }.buttonStyle(ActionStyle())
                    BrowserHelp(usesPlan: model.options.usesPlan)
                }.frame(maxWidth: .infinity, alignment:.leading).padding(28)
            }.disabled(!model.idle)
        } else if model.controller == nil {
            Intro(title: model.connecting ? "Checking access…" : "Allow Accessibility access",
                  caption: "Flow Voice uses its built-in controller to read and operate the window you choose.") {
                Button { model.showController = true } label: {
                    Label("Permissions", systemImage: "lock.shield")
                }.buttonStyle(ActionStyle())
                Button("Check again", action: model.connect).buttonStyle(ActionStyle(main: true))
                if model.options.usesPlan { browserButton }
            }.disabled(model.connecting)
        } else if model.options.usesPlan {
            Intro(title: "Choose an app for button commands",
                  caption: "Select a running app or try Flow Practice. Turn off Button commands only in Task tools to speak freely.") {
                TargetMenu(model: model, targets: model.targets)
                Button("Open practice window", action: model.practice).buttonStyle(ActionStyle())
                browserButton
            }.disabled(!model.idle)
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

    private var browserButton: some View {
        Button { model.selectSurface(.browser) } label: {
            Label("Browser", systemImage: "globe")
        }.buttonStyle(ActionStyle())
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
    var changing = false
    var pinned: (() -> Void)? = nil
    var body: some View {
        Menu {
            if changing {
                if !model.autoTargets {
                    Button("Automatic app selection", action: model.useAutomaticTarget)
                }
                if !model.options.browser {
                    Button("Browser") { model.selectSurface(.browser) }
                }
                Button("Open practice window") {
                    if model.options.browser { model.selectSurface(.tasks) }
                    model.practice()
                }
                Divider()
            }
            ForEach(targets.apps) { app in
                if !changing || !app.isPractice {
                    Button {
                        if model.options.browser { model.selectSurface(.tasks) }
                        model.selectTarget(app)
                        pinned?()
                    } label: {
                        Text("\(app.name)  ·  \(app.id)")
                    }
                }
            }
            Divider()
            Button("Refresh apps", action: targets.refresh)
        } label: {
            Label(changing && !model.autoTargets ? "Change target" : "Choose app", systemImage: "macwindow")
        }.menuStyle(.borderlessButton).fixedSize()
        .padding(.horizontal, 14).frame(height: 36)
        .background(model.options.usesPlan && !changing ? Color.wash : Color.clear, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.hairline).allowsHitTesting(false))
    }
}

private struct PlannedDraft: View {
    @ObservedObject var model: VoiceModel
    @ObservedObject var listener: ContinuousListener

    private var example: String? {
        if model.autoTargets { return "Open Calculator" }
        if model.options.browser { return "Open https://example.org, then read page" }
        return model.target?.isPractice == true ? "Click Blue, then click Green" : nil
    }

    private var instruction: (title: String, hint: String) {
        if model.phase == .recording || (listener.recording && listener.holding) {
            return model.text.isEmpty
                ? ("Listening", "Pause when you’re done. Flow will prepare a plan for your approval.")
                : ("Adding to your draft", "Pause when you’re done. Check the combined text before choosing Review task.")
        }
        if model.phase == .inspecting {
            return ("Checking the window", "Choose a control to add it to your draft.")
        }
        if model.phase == .starting || listener.state == .starting {
            return ("Starting the microphone", "Wait for Listening, then speak your task.")
        }
        if model.phase == .transcribing || listener.state == .transcribing {
            return ("Checking what you said", "You’ll see the request before Flow takes action.")
        }
        if model.needsTarget {
            return ("Which app should Flow use?", listener.active
                    ? "Stop the mic to choose a running app. Your draft will stay here."
                    : "Choose the app you meant so Flow can prepare this request.")
        }
        if listener.recording && model.text.isEmpty {
            return ("What would you like to do?", "Speak a command and pause. You’ll review the plan before it runs.")
        }
        if !model.text.isEmpty {
            return ("Check your draft", "Choose Review task to prepare a plan, or press ⌘Return.")
        }
        if model.autoTargets {
            return ("What would you like to do?", listener.active
                    ? "Resume the mic to speak, or type your task below."
                    : "Click Speak and name an app or describe your task. Pause to see the plan.")
        }
        let title = model.options.browser ? "What should Flow do in the browser?" :
            "What should Flow do in " + (model.target?.name ?? "this app") + "?"
        return (title, listener.active
                ? "Type a task below or resume the mic to speak."
                : "Click Speak and pause when you’re done, or type a task below.")
    }

    var body: some View {
        let step = instruction
        VStack(spacing: 12) {
            Spacer(minLength: 0)
            if model.autoTargets && model.idle && model.text.isEmpty && !listener.active && model.error.isEmpty {
                ViewThatFits(in: .vertical) {
                    Wave()
                    Color.clear.frame(height: 0)
                }
            }
            Text(verbatim: step.title).font(.system(size: 26, weight: .semibold, design: .rounded))
                .lineLimit(2).accessibilityAddTraits(.isHeader)
            Text(step.hint).font(.system(size: 14)).foregroundStyle(Color.muted)
            if model.needsTarget {
                TargetMenu(model: model, targets: model.targets)
                    .disabled(listener.active || model.connecting || !model.idle)
            } else if model.options.browser {
                Text("Start with a public URL. Flow opens a temporary browser to prepare the task.")
                    .foregroundStyle(Color.muted)
            } else if model.computerMode == .buttons {
                Text("Button commands only. Change this in Task tools.").foregroundStyle(Color.muted)
            }
            if let example, model.idle && model.text.isEmpty && !listener.active && !model.needsTarget {
                Button {
                    model.draft = example
                    if model.autoTargets { model.submit() }
                } label: {
                    Label("Try “" + example + "”", systemImage: "text.badge.plus")
                }.buttonStyle(ActionStyle()).help(model.autoTargets ? "Prepare an example for review" : "Use this example as an editable draft")
            }
            if model.options.localVision || model.options.requestsPlannerImage || model.options.allowSwitch {
                Text([model.options.localVision ? "Local vision on" : nil,
                      model.options.requestsPlannerImage ? "Masked layout on review" : nil,
                      model.options.allowSwitch ? "App switching on approval" : nil]
                    .compactMap { $0 }.joined(separator: " · "))
                    .foregroundStyle(Color.violet)
            }
            Spacer(minLength: 0)
        }.font(.callout).lineSpacing(3).multilineTextAlignment(.center)
            .padding(.horizontal, 24).frame(maxWidth: .infinity)
    }
}

private struct TaskSetup: View {
    @ObservedObject var model: VoiceModel

    private var examples: [String] {
        ["Click Blue, then click Green", "Set Note to hello", "Type hello", "Press Command+Z", "Scroll down",
         "Wait for Blue", "Watch for Blue then click Green", "Read window", "Undo"]
    }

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
                    Label("Planner · " + model.options.plannerLabel, systemImage: "slider.horizontal.3")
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

struct PlanOptions: View {
    @ObservedObject var model: VoiceModel
    private final class WindowSelection: ObservableObject { @Published var windows = [Targets.Window]() }
    @StateObject private var menu = WindowSelection()

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Toggle("Approve each action", isOn: Binding(
                get: { model.reviewMode == .action }, set: model.setApproveEachAction))
            Text("This setting applies to the reviewed editor. The desktop conversation only asks before risky actions.")
                .foregroundStyle(Color.muted)
            if !model.options.browser && model.target != nil {
                Menu(model.options.windowID.map { "Window #\($0)" } ?? "Choose window") {
                    Button("Only visible window") { choose(nil) }
                    ForEach(menu.windows) { window in
                        Button(window.label) { choose(window.id) }
                    }
                    Divider()
                    Button("Refresh windows", action: refresh)
                }.fixedSize().onChange(of: model.target, initial: true) { refresh() }
            }
            if model.ready && model.computerMode != .buttons {
                Toggle("Use local vision", isOn: $model.options.localVision)
                Text("Allow temporary captures of this target for this task when labels are missing. Captures stay on this Mac.")
                    .foregroundStyle(Color.muted)
                if model.options.localVision && !model.options.browser {
                    Text("For an unlabeled rectangle tool, try “Click this” and choose the identified control.")
                        .foregroundStyle(Color.muted)
                }
            }
        }.font(.callout).toggleStyle(.checkbox)
    }

    private func refresh() {
        menu.windows = model.target.map { model.targets.windows(for: $0) } ?? []
    }

    private func choose(_ id: UInt32?) {
        model.options.selectWindow(id)
    }
}

private struct PlannerSettings: View {
    @Binding var options: TaskOptions
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Planner and permissions").font(.headline)
            Picker("Planner", selection: $options.planner) {
                ForEach(TaskOptions.Planner.allCases, id: \.self) { planner in
                    Text(planner == .cli ? options.cliLabel : planner.rawValue).tag(planner)
                }
            }.pickerStyle(.segmented).labelsHidden()
                .onChange(of: options.planner) { options.vision = false }
            if options.planner == .offline {
                Text(options.usesPlan
                     ? "Use exact commands such as “Click Blue” or “Read Status” without sharing content with a model."
                     : "Use commands such as “Click Blue” or “Scroll down” without sharing window content with a model.")
            } else if options.planner == .cli && !options.validProvider {
                Text("\(options.cliLabel) is unavailable for planning. Choose another CLI in General → AI provider.")
                    .foregroundStyle(.orange)
            } else {
                if options.planner == .local {
                    TextField("Port and model, e.g. 1234/my-model", text: $options.localModel)
                        .textFieldStyle(.roundedBorder)
                        .onChange(of: options.localModel) {
                            if options.usesPlan { options.vision = false }
                        }
                }
                if options.usesPlan {
                    Text("Exact commands stay local. When planning is needed, review the goal and control details before sharing.")
                    if options.planner == .local {
                        Text("A local server can forward data. Choose one you trust.").foregroundStyle(Color.muted)
                    }
                } else {
                    Text("This model can receive the task, replies and window content. Only choose a provider you trust.")
                }
                if !options.browser && !options.buttons {
                    if options.usesPlan && options.supportsImages {
                        Toggle("Offer a masked layout for this task", isOn: $options.vision)
                            .disabled(!options.validProvider)
                        Text("After review, share at most one image showing the layout of shared controls. App pixels and local vision captures stay private.")
                            .font(.callout).foregroundStyle(Color.muted)
                    } else if options.supportsImages {
                        Toggle("Include window screenshots", isOn: $options.vision)
                    } else {
                        Text("\(options.cliLabel) receives text only. Screenshots are off.").foregroundStyle(Color.muted)
                    }
                }
            }
            if !options.browser && !options.buttons {
                Divider()
                Toggle("Allow switching apps after approval", isOn: $options.allowSwitch)
                Text(options.usesPlan
                     ? "For this task, use “Switch to” followed by a running app’s name. Confirm the switch and review actions in the new window."
                     : "Use “Focus” followed by the running app’s name to request a switch.")
                    .font(.callout).foregroundStyle(Color.muted)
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
            Text(model.options.usesPlan
                 ? "Screen Recording allows optional local vision to check the selected window. Those captures stay on this Mac."
                 : "Screen Recording is only needed to include window screenshots in model requests.")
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

private struct GrillToolbar: View {
    @ObservedObject var model: VoiceModel

    var body: some View {
        let editing = model.grillRevision != nil || model.grillWrapping
        let attached = model.annotation != nil || model.pendingAnnotation != nil
        let canPrepare = model.canEditInterview && model.text.isEmpty && model.canSendQuestion
        HStack(spacing: 12) {
            Button(action: model.toggleGrill) {
                Label("Grill me", systemImage: model.grilling ? "checkmark.bubble.fill" : "bubble.left.and.text.bubble.right")
                    .fontWeight(.semibold).foregroundStyle(Color.violet)
                    .padding(.horizontal, 11).frame(height: 29)
                    .background(model.grilling ? Color.wash : Color.rail, in: Capsule())
            }.buttonStyle(.plain).fixedSize()
                .accessibilityValue(model.grilling ? "On" : "Off")
                .help(model.grilling ? "Return to regular Ask" : "Explore an idea one question at a time")
                .disabled(!model.canToggleGrill)
            if editing && model.idle {
                Text(model.grillWrapping ? "Send to get a plan for review." : "Sending your revision reopens later decisions.")
                Spacer(minLength: 0)
                Button(model.grillWrapping ? "Cancel wrap-up" : "Cancel revision", action: model.cancelGrillEdit)
                    .fixedSize().disabled(!model.canEditInterview)
                    .foregroundStyle(Color.violet)
                    .help("Cancel this edit and keep your previous decisions")
            } else if model.grilling && model.grillStarted {
                let decisions = model.grillDecisions
                let reviewedPlan = model.turns.last?.isGrillPlan == true
                if reviewedPlan { Text(decisions.isEmpty ? "Describe a new idea." : "Describe a new idea or revisit a decision.") }
                Spacer(minLength: 0)
                if !decisions.isEmpty {
                    Menu {
                        ForEach(decisions.indices, id: \.self) { index in
                            let entry = decisions[index]
                            Button { model.grillRevisit(index) } label: {
                                Text("\(index + 1). \(entry.question.prefix(75))  ·  \(entry.answer.prefix(60))")
                            }
                        }
                    } label: {
                        Label("Revisit", systemImage: "arrow.uturn.backward")
                    }.menuStyle(.borderlessButton).fixedSize()
                        .help("Edit a previous answer")
                        .disabled(!canPrepare)
                }
                if !reviewedPlan {
                    Button(action: model.grillWrapUp) {
                        Label("Wrap up", systemImage: "checklist")
                    }.fixedSize().help("Prepare a request for a plan you can review before making changes")
                        .disabled(!canPrepare)
                }
            } else {
                if attached {
                    Text("Remove the image to use Grill me.")
                } else if !model.continuingChat {
                    Text("Select “Save chat on this Mac” to use Grill me.")
                } else {
                    Text(model.grilling ? "Use your voice or type your idea below." : "Explore an idea one question at a time.")
                }
                Spacer(minLength: 0)
            }
        }.font(.system(size: 13)).foregroundStyle(Color.muted)
            .padding(.horizontal, 28).padding(.top, 12)
    }
}

private struct ConversationView: View {
    @ObservedObject var model: VoiceModel

    private func question(_ text: String) -> some View {
        Text(verbatim: text).padding(.horizontal, 16).padding(.vertical, 11)
            .background(Color.wash, in: RoundedRectangle(cornerRadius: 16))
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.leading, 44)
    }

    var body: some View {
        ScrollViewReader { reader in
            if !model.turns.isEmpty {
                HStack {
                    Text("\(model.turns.count) " + (model.turns.count == 1 ? "turn" : "turns"))
                    Spacer()
                    Button("First") { if let id = model.turns.first?.id { reader.scrollTo(id, anchor: .top) } }
                    Button("Latest") {
                        if model.phase == .asking { reader.scrollTo("pending", anchor: .bottom) }
                        else if model.grillRevision != nil { reader.scrollTo("revision", anchor: .top) }
                        else if let id = model.turns.last?.id { reader.scrollTo(id, anchor: .top) }
                    }
                }.buttonStyle(.plain).font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Color.muted).padding(.horizontal, 32).padding(.top, 12)
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 22) {
                    ForEach(model.turns) { turn in
                        question(turn.question).id(turn.id)
                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                Label(turn.provider, systemImage: "sparkles").foregroundStyle(Color.violet)
                                if let elapsed = turn.elapsed {
                                    Text(elapsed).fixedSize().monospacedDigit()
                                        .accessibilityLabel("Elapsed time").accessibilityValue(elapsed)
                                        .foregroundStyle(Color.muted).fontWeight(.regular)
                                }
                                if let activity = turn.activity {
                                    Text("·  " + activity.actionCount).monospacedDigit()
                                        .foregroundStyle(Color.muted).fontWeight(.regular)
                                        .help(activity.breakdown)
                                        .accessibilityLabel("\(activity.actionCount) completed")
                                        .accessibilityValue(activity.breakdown)
                                }
                                Spacer()
                                let reading = model.speakingID == turn.id
                                Button { model.read(turn) } label: {
                                    Label(reading ? "Stop" : "Read aloud",
                                          systemImage: reading ? "stop.fill" : "speaker.wave.2")
                                }.buttonStyle(.plain).foregroundStyle(Color.violet).disabled(!model.idle)
                                    .help(reading ? "Stop reading" : "Read this answer aloud")
                                Button {
                                    NSPasteboard.general.clearContents()
                                    NSPasteboard.general.setString(turn.answer, forType: .string)
                                } label: { Image(systemName: "doc.on.doc") }
                                .buttonStyle(.plain).help("Copy answer").accessibilityLabel("Copy answer")
                            }.font(.system(size: 13, weight: .semibold))
                            let activePassage = model.speakingID == turn.id ? model.readingLine : nil
                            if model.grillLab, let card = turn.grillCard {
                                let active = model.grillPromptID == turn.id && model.grilling &&
                                    model.grillStarted && model.grillRevision == nil
                                GrillQuestion(model: model, card: card, active: active, activePassage: activePassage)
                            } else {
                                if model.grillLab && turn.isGrillPlan {
                                    Label("Plan for review", systemImage: "checklist")
                                        .font(.callout.weight(.semibold)).foregroundStyle(Color.violet)
                                }
                                AskMarkdown(turn.answer, activePassage: activePassage)
                            }
                        }
                    }
                    if model.grilling, let index = model.grillRevision {
                        VStack(alignment: .leading, spacing: 10) {
                            Label("Revisiting decision \(index + 1)", systemImage: "arrow.uturn.backward")
                                .font(.callout.weight(.semibold)).foregroundStyle(Color.violet)
                            if let prompt = model.grillPrompt {
                                GrillQuestion(model: model, card: prompt, active: true)
                            } else if model.grillDecisions.indices.contains(index) {
                                Text(verbatim: model.grillDecisions[index].question).font(.headline)
                            }
                        }.id("revision")
                    }
                    if model.phase == .asking { question(model.text).id("pending") }
                }.font(.system(size: 15)).textSelection(.enabled)
                    .padding(.horizontal, 32).padding(.vertical, 23)
            }
            .onChange(of: model.turns.last?.id, initial: true) {
                if model.phase != .asking, let id = model.turns.last?.id { reader.scrollTo(id, anchor: .top) }
            }
            .onChange(of: model.phase, initial: true) {
                if model.phase == .asking { reader.scrollTo("pending", anchor: .bottom) }
            }
            .onChange(of: model.readingLine) {
                if model.readingLine != nil { reader.scrollTo(SpokenPassageHighlight.anchor, anchor: .center) }
            }
            .onChange(of: model.grillRevision) {
                if model.grillRevision != nil { reader.scrollTo("revision", anchor: .top) }
            }
        }.padding(.bottom, 12)
    }
}

private struct GrillQuestion: View {
    @ObservedObject var model: VoiceModel
    let card: GrillCard
    let active: Bool
    var activePassage: Int?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if active && model.grillRevision == nil {
                let decisions = model.grillDecisions
                if !decisions.isEmpty {
                    DisclosureGroup("\(decisions.count) " + (decisions.count == 1 ? "decision" : "decisions")) {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(decisions.indices, id: \.self) { index in
                                let entry = decisions[index]
                                Text(verbatim: entry.question).foregroundStyle(Color.muted)
                                Label { Text(verbatim: entry.answer) } icon: {
                                    Image(systemName: "checkmark").foregroundStyle(.green)
                                }
                            }
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                    }.font(.callout)
                }
                Text("Question \(decisions.count + 1)").font(.callout.weight(.semibold)).foregroundStyle(Color.violet)
            }
            Text(verbatim: card.question).font(active ? .title3.weight(.semibold) : .headline)
                .fixedSize(horizontal: false, vertical: true)
                .background(SpokenPassageHighlight(active: activePassage == 1))
            Text(verbatim: card.recommendation).lineSpacing(3).fixedSize(horizontal: false, vertical: true)
                .background(SpokenPassageHighlight(active: activePassage == 2))
            if active && !model.grillWrapping {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) { choices }.fixedSize()
                    VStack(alignment: .leading, spacing: 8) { choices }
                }
            }
            if !card.why.isEmpty {
                DisclosureGroup {
                    Text(verbatim: card.why).foregroundStyle(Color.muted)
                        .fixedSize(horizontal: false, vertical: true).padding(12)
                        .background(Color.rail, in: RoundedRectangle(cornerRadius: 10))
                } label: {
                    Text("Why?").fontWeight(.medium).foregroundStyle(Color.violet)
                }.font(.callout).help("Show or hide the reasoning behind the recommendation")
            }
        }
    }

    private var choices: some View {
        ForEach(card.choices.indices, id: \.self) { index in
            let choice = card.choices[index]
            Button { model.grillChoose(choice) } label: {
                HStack(spacing: 6) {
                    if index == 0 { Image(systemName: "sparkles") }
                    Text(verbatim: choice).fixedSize(horizontal: false, vertical: true)
                }
                .font(.system(size: 13, weight: .semibold)).multilineTextAlignment(.leading)
                .foregroundStyle(index == 0 ? Color.violet : Color.ink)
                .padding(.horizontal, 12).padding(.vertical, 9)
                .background(index == 0 ? Color.wash : Color.paper, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(index == 0 ? .clear : Color.hairline))
            }.buttonStyle(.plain)
                .disabled(!model.canEditInterview || !model.canSendQuestion || !model.text.isEmpty)
                .help(index == 0 ? "Use the recommended reply as a draft" : "Use this reply as a draft")
                .accessibilityLabel(index == 0 ? "Recommended, " + choice : choice)
        }
    }
}
