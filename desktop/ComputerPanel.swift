import AppKit
import Combine
import SwiftUI

struct ComputerConversationEntry: View {
    @ObservedObject var model: VoiceModel

    var body: some View {
        VStack(spacing: 16) {
            Spacer(minLength: 0)
            FlowMark(animated: false).scaleEffect(1.24).padding(.bottom, 10)
            Text(model.conversationActive ? "Flow is on your desktop" : "Talk or type to Flow")
                .font(.system(size: 27, weight: .semibold, design: .rounded))
            Text(caption).font(.system(size: 14)).foregroundStyle(Color.muted)
                .multilineTextAlignment(.center).lineSpacing(4).frame(maxWidth: 425)
            HStack(spacing: 10) {
                if model.conversationActive {
                    Button("Stop", action: FlowWorkspace.shared.stopConversation)
                        .buttonStyle(ActionStyle())
                } else if !model.options.browser && !model.connecting && model.controller == nil {
                    Button("Permissions") { model.showController = true }.buttonStyle(ActionStyle())
                }
                Button { FlowWorkspace.shared.startConversation(model) } label: {
                    Label(model.conversationActive ? "Show on desktop" : "Start on desktop", systemImage: "waveform")
                }.buttonStyle(ActionStyle(main: true))
            }.padding(.top, 4)
            Spacer(minLength: 0)
        }.padding(.horizontal, 22).frame(maxWidth: .infinity)
    }

    private var caption: String {
        if model.conversationActive {
            return "Keep this pane open while you work. Click the floating mark to type, or the stop square to end the session."
        }
        let destination = model.options.browser ? "Flow’s private browser" :
            (model.target?.isPractice == true ? "Flow Practice" : "the app you’re using")
        return "Use the mic or type in the floating bar to work in \(destination). Only critical actions need confirmation."
    }
}

/// One panel per explicitly started session. The workspace owns the model and
/// microphone. Routine progress never activates Flow over the user's app.
@MainActor
final class ComputerPanel: NSPanel {
    private weak var model: VoiceModel?
    private weak var listener: ContinuousListener?
    private var session: AnyCancellable?
    private let ink = ResultMark()
    let actionFeedback = ActionFeedback()
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    init(model: VoiceModel, listener: ContinuousListener, screen: NSScreen?) {
        let visible = (screen ?? .main)?.visibleFrame ?? .zero
        let initial = NSRect(x: visible.midX - 190, y: visible.maxY - 80, width: 380, height: 56)
        super.init(contentRect: initial, styleMask: [.borderless, .nonactivatingPanel],
                   backing: .buffered, defer: false)
        self.model = model
        self.listener = listener
        title = "Flow Computer Use"
        isReleasedWhenClosed = false
        level = .floating
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        isOpaque = false
        backgroundColor = .clear
        isMovableByWindowBackground = true
        ink.sessionPanel = self
        actionFeedback.attach(model, panel: self)
        let hud = ComputerHUD(model: model, listener: listener, ink: ink,
                              resize: { [weak self] size in self?.resize(to: size) },
                              releaseEditor: { [weak self] in self?.releaseEditor() },
                              stop: { [weak self] in self?.stopSession() })
        let host = NSHostingView(rootView: hud)
        host.sizingOptions = []
        contentView = host
        session = model.$conversationActive.dropFirst().sink { [weak self] active in
            if !active { self?.tearDown() }
        }
    }

    private func resize(to size: CGSize) {
        guard contentView != nil, size.width > 0, size.height > 0, let visible = (screen ?? .main)?.visibleFrame else { return }
        // Keep the top edge and horizontal center fixed as the pill expands.
        let width = ceil(size.width), height = ceil(size.height)
        let x = max(visible.minX, min(frame.midX - width / 2, visible.maxX - width))
        let y = max(visible.minY, min(frame.maxY - height, visible.maxY - height))
        let next = NSRect(x: x.rounded(), y: y.rounded(), width: width, height: height)
        if frame != next { setFrame(next, display: true) }
    }

    private func releaseEditor() {
        makeFirstResponder(nil)
        if isKeyWindow {
            // A nonactivating key panel can still own keyboard input.
            orderOut(nil)
            orderFrontRegardless()
        }
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        // The floating field is outside Rune's workspace editor hierarchy.
        guard event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command,
              let editor = firstResponder as? NSText, editor.window === self else {
            return super.performKeyEquivalent(with: event)
        }
        switch event.charactersIgnoringModifiers {
        case "a": editor.selectAll(nil)
        case "x": editor.cut(nil)
        case "c": editor.copy(nil)
        case "v": editor.paste(nil)
        default: return super.performKeyEquivalent(with: event)
        }
        return true
    }

    func stopSession() {
        guard session != nil else { return }
        model?.endComputerConversation()
        tearDown()
    }

    private func tearDown() {
        guard session != nil else { return }
        session = nil
        actionFeedback.detach()
        ink.hide()
        listener?.stop()
        orderOut(nil)
        contentView = nil
    }

    override func cancelOperation(_ sender: Any?) { stopSession() }
}

private struct FlowMark: View {
    let animated: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        // Animate only the heights. The host window is independently resizing
        // between a composer and a pill, and must never animate the bar origins.
        TimelineView(.animation(minimumInterval: 0.05, paused: !animated || reduceMotion)) { clock in
            HStack(spacing: 3) {
                ForEach(0..<4, id: \.self) { i in
                    let phase = clock.date.timeIntervalSinceReferenceDate * 5 - Double(i)
                    let factor = animated && !reduceMotion ? 0.82 + 0.18 * cos(phase) : 1
                    Capsule().fill(.white).frame(width: 3.5, height: [11, 22, 15, 19][i] * factor)
                }
            }
        }
        .frame(width: 44, height: 44)
        .background(RadialGradient(colors: [Color(red: 0.93, green: 0.86, blue: 1),
                                             Color(red: 0.66, green: 0.5, blue: 0.97),
                                             Color(red: 0.41, green: 0.28, blue: 0.87)],
                                   center: UnitPoint(x: 0.34, y: 0.16), startRadius: 0, endRadius: 35),
                    in: Circle())
        .overlay(Circle().stroke(.white.opacity(0.4), lineWidth: 1.3))
        .accessibilityHidden(true)
    }
}

private struct ComputerHUD: View {
    @ObservedObject var model: VoiceModel
    @ObservedObject var listener: ContinuousListener
    let ink: ResultMark
    let resize: (CGSize) -> Void
    let releaseEditor: () -> Void
    let stop: () -> Void
    private final class Editor: ObservableObject {
        @Published var input = ""
        @Published var typing = true
    }
    @StateObject private var editor = Editor()
    @FocusState private var editing: Bool

    var body: some View {
        VStack(spacing: 8) {
            if editor.typing || (!listener.active && model.task == nil) {
                composer
            }
            if let task = model.task {
                ComputerTurn(task: task, model: model, listener: listener, ink: ink,
                             compact: !editor.typing, toggle: toggle, stop: stop)
                    .id(ObjectIdentifier(task))
            } else if !editor.typing && listener.active {
                SessionPill(status: microphoneStatus, toggle: toggle, stop: stop)
            }
            if let reply = model.conversationReply, !listener.holding {
                Text(verbatim: reply).frame(maxWidth: 340).fixedSize(horizontal: false, vertical: true).card()
            }
            if !model.error.isEmpty || !listener.error.isEmpty {
                VStack(spacing: 8) {
                    Text(verbatim: model.error.isEmpty ? listener.error : model.error)
                        .frame(maxWidth: 340).fixedSize(horizontal: false, vertical: true)
                    if model.idle, !model.connecting, !model.options.browser, model.controller == nil {
                        Button("Check Mac access again", action: model.connect)
                            .buttonStyle(ActionStyle())
                    }
                }.card()
            }
        }
        .fixedSize().font(.system(size: 14, weight: .medium))
        .foregroundStyle(.white).buttonStyle(.plain).tint(.white).preferredColorScheme(.dark)
        .onGeometryChange(for: CGSize.self, of: { $0.size }, action: resize)
        .onChange(of: model.error) { if !model.error.isEmpty { listener.speakComputerError() } }
        .onChange(of: model.conversationReply) { listener.speakConversationReply() }
        .onChange(of: listener.holding) {
            if listener.holding {
                ink.hide()
                if editor.input.isEmpty { collapse() }
            }
        }
        .onChange(of: model.task.map(ObjectIdentifier.init)) {
            if editor.input.isEmpty { collapse() }
        }
    }

    private var microphoneStatus: String {
        switch listener.state {
        case .off, .paused: return "Mic off"
        case .starting: return "Connecting…"
        case .transcribing: return "Checking…"
        default: return "Listening"
        }
    }

    private var composer: some View {
        HStack(spacing: 9) {
            Button(action: toggle) { FlowMark(animated: listener.recording).scaleEffect(0.8) }
                .help("Drag to move").accessibilityLabel(canCollapse ? "Collapse composer" : "Focus request")
                .movableMark()
            TextField("Talk or type…", text: $editor.input)
                .textFieldStyle(.plain).font(.system(size: 16))
                .focused($editing).onSubmit(submit)
                .onChange(of: editor.input.isEmpty) {
                    if !editor.input.isEmpty {
                        ink.hide()
                        listener.stopSpeaking()
                        model.interruptComputerTurn()
                    }
                }
            if !editor.input.isEmpty {
                Button(action: submit) { Image(systemName: "arrow.up.circle.fill").font(.system(size: 23)) }
                    .disabled(listener.holding || !FlowTask.accepts(editor.input))
                    .accessibilityLabel("Send request")
            }
            if listener.active {
                Button { listener.spokenReplies.toggle() } label: {
                    Image(systemName: listener.spokenReplies ? "speaker.wave.2.fill" : "speaker.slash")
                        .frame(width: 24, height: 28)
                }.accessibilityLabel(listener.spokenReplies ? "Mute spoken replies" : "Enable spoken replies")
            }
            Button {
                if listener.active { listener.stop() }
                else { listener.start(model); if listener.active && editor.input.isEmpty { collapse() } }
            } label: {
                Image(systemName: listener.active ? "mic.fill" : "mic").font(.system(size: 18))
                    .foregroundStyle(listener.active ? Color.cyan : Color.white).frame(width: 24, height: 28)
            }
            .accessibilityLabel(listener.active ? "Mute microphone" : "Start listening")
            StopSquare(stop: stop)
        }.padding(.leading, 4).padding(.trailing, 12).padding(.vertical, 4)
            .frame(width: 380).pill()
    }

    private func toggle() {
        if editor.typing && canCollapse { collapse() }
        else { editor.typing = true; editing = true }
    }

    private var canCollapse: Bool { model.task != nil || listener.active }

    private func collapse() {
        editing = false
        releaseEditor()
        editor.typing = false
    }

    private func submit() {
        guard !listener.holding, FlowTask.accepts(editor.input) else { return }
        let words = editor.input
        collapse()
        listener.stopSpeaking()
        model.submitComputerTurn(words)
        if model.error.isEmpty { editor.input = "" }
        else { editor.typing = true }
    }
}

private struct SessionPill: View {
    let status: String
    let toggle: () -> Void
    let stop: () -> Void
    var progress: TurnProgress?

    var body: some View {
        VStack(spacing: -4) {
            Button(action: toggle) { FlowMark(animated: true) }
                .help("Click to type, drag to move").accessibilityLabel("Talk or type")
                .movableMark().zIndex(1)
            HStack(spacing: 9) {
                Button(action: toggle) {
                    if let progress { progress }
                    else { Text(verbatim: status) }
                }.accessibilityHint("Show the composer")
                StopSquare(stop: stop)
            }.padding(.leading, 15).padding(.trailing, 6).padding(.vertical, 5).pill()
        }
    }
}

// Keep the stop button still as step counts, action names and elapsed time
// change. Labels come from operation codes, never field contents or app text.
private struct TurnProgress: View {
    let label: String
    let step: Int?
    let total: Int
    let start: ContinuousClock.Instant
    let end: ContinuousClock.Instant?
    let verified: Bool

    var body: some View {
        HStack(spacing: 8) {
            if verified {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(.mint)
                    .accessibilityHidden(true)
            }
            Text(verbatim: label).lineLimit(1).minimumScaleFactor(0.85)
            Spacer(minLength: 0)
            if let step, total > 0, (1...total).contains(step) {
                Text("\(step)/\(total)").foregroundStyle(Color(red: 0.8, green: 0.72, blue: 1))
                    .accessibilityLabel("Step \(step) of \(total)")
            }
            if let end {
                elapsed(end)
            } else {
                TimelineView(.periodic(from: .now, by: 0.25)) { _ in elapsed(.now) }
            }
        }
        .monospacedDigit().frame(width: 214, height: 25)
        .accessibilityElement(children: .combine)
    }

    private func elapsed(_ now: ContinuousClock.Instant) -> some View {
        let seconds = max(0, start.duration(to: now).components.seconds)
        return Text(verbatim: String(format: "%lld:%02lld", seconds / 60, seconds % 60))
            .font(.system(size: 12, weight: .medium, design: .monospaced))
            .foregroundStyle(.white.opacity(0.72)).accessibilityLabel("\(seconds) seconds elapsed")
    }
}

private struct StopSquare: View {
    let stop: () -> Void

    var body: some View {
        Button(action: stop) {
            RoundedRectangle(cornerRadius: 2).fill(Color.black).frame(width: 10, height: 10)
                .frame(width: 25, height: 25).background(.white, in: Circle()).contentShape(Circle())
        }.help("End Computer Use").accessibilityLabel("Stop Computer Use")
    }
}

private extension View {
    @ViewBuilder func movableMark() -> some View {
        if #available(macOS 15, *) { simultaneousGesture(WindowDragGesture()) }
        else { self }
    }

    func pill() -> some View {
        background(Color(white: 0.105).opacity(0.97), in: Capsule())
            .overlay(Capsule().strokeBorder(.white.opacity(0.18)))
    }

    func card() -> some View {
        padding(15).background(Color(white: 0.105).opacity(0.97), in: RoundedRectangle(cornerRadius: 18))
            .overlay(RoundedRectangle(cornerRadius: 18).strokeBorder(.white.opacity(0.15)))
    }
}

/// Observe the active task independently. A new identity cancels pending
/// presentation timers and invalidates every button from the previous turn.
private struct ComputerTurn: View {
    @ObservedObject var task: FlowTask
    @ObservedObject var model: VoiceModel
    @ObservedObject var listener: ContinuousListener
    let ink: ResultMark
    let compact: Bool
    let toggle: () -> Void
    let stop: () -> Void
    private final class TurnState: ObservableObject {
        @Published var end: ContinuousClock.Instant?
        @Published var showProgress = true
        @Published var showResult = true
        @Published var guidanceFailed = false
        @Published var enabledPrompt: UUID?
    }
    @StateObject private var turn = TurnState()

    private var progress: TurnProgress? {
        guard turn.showProgress, !listener.holding, task.cleanupWarning == nil else { return nil }
        if task.continuesAfterLaunch && task.stage == .finished {
            guard model.error.isEmpty, model.conversationReply == nil else { return nil }
            return TurnProgress(label: "Checking window", step: nil, total: 0,
                                start: task.turnStarted, end: nil, verified: false)
        }
        // Finishing the protocol also retires the input channel, so
        // interruptPending only distinguishes a pause during active work.
        let verified = task.stage == .finished && task.outcome == "verified"
            && !task.receipts.isEmpty && task.requestedMedia == nil && !task.exportFailed && !turn.guidanceFailed
        guard verified || (task.stage == .working && task.plan?.interruptPending != true) else { return nil }
        let action = verified ? nil : task.liveAction
        return TurnProgress(label: verified ? task.title : action.map { FlowTask.actionLabel($0.operation) } ?? status,
                            step: verified ? task.receipts.count : action?.ordinal,
                            total: task.plan?.total ?? 0, start: task.turnStarted, end: turn.end, verified: verified)
    }

    private var status: String {
        if listener.holding { return "Listening" }
        if task.stage == .working && task.plan?.interruptPending == true { return "Pausing…" }
        switch task.stage {
        case .approval: return "Please confirm"
        case .review: return "Checking…"
        case .working: return "Working"
        case .question: return "Your input"
        case .paused: return "Paused"
        case .stopping: return "Stopping…"
        case .failed, .finished: return listener.recording ? "Listening" : "Talk or type"
        }
    }

    var body: some View {
        VStack(spacing: 8) {
            if compact {
                SessionPill(status: status, toggle: toggle, stop: stop, progress: progress)
            } else if let progress {
                progress.padding(.horizontal, 14).padding(.vertical, 5).pill()
            }
            if let message = task.cleanupWarning {
                notice(message, acknowledge: true)
            } else if task.stage == .approval || task.stage == .question {
                decision
            } else if task.stage == .review && task.redo != nil {
                Button("Check \(task.redo == true ? "redo" : "undo") in the original app", action: task.start)
                    .card().disabled(listener.holding)
            } else if task.stage == .paused {
                HStack {
                    Text("Paused").foregroundStyle(.secondary)
                    Button("Cancel", action: task.stop)
                    let prompt = task.promptID
                    Button("Resume") { task.respond(.resume, prompt: prompt) }
                        .disabled(listener.holding || !task.readyForCorrection)
                }.card()
            } else if task.stage == .failed || (task.stage == .finished &&
                        (!compact || (turn.showResult && (task.guidance == nil || turn.guidanceFailed ||
                                                          task.verifiedSwitch != nil || task.demonstration != nil)))) {
                notice(task.status, acknowledge: task.outcome == "uncertain")
            }
        }
        .task(id: task.stage) {
            guard task.stage == .finished, !task.continuesAfterLaunch else { return }
            turn.end = .now
            do { try await Task.sleep(for: .seconds(2)) } catch { return }
            turn.showProgress = false
        }
        .task(id: task.stage) {
            guard model.task === task, model.conversationActive, !listener.holding else { return }
            guard task.stage == .finished, task.outcome == "verified", task.cleanupWarning == nil else {
                listener.speakComputerResult(task)
                return
            }
            if let guidance = task.guidance {
                await ink.show(guidance, exporting: task.requestedMedia != nil)
                guard !Task.isCancelled, model.task === task, model.conversationActive,
                      !listener.holding else { return }
                if ink.visible {
                    task.guidedElement = ink.lastElement
                    if task.demonstration != nil {
                        await ConversationMedia.capture(task, mark: ink) {
                            model.task === task && model.conversationActive && !listener.holding
                        }
                        guard !Task.isCancelled, model.task === task, model.conversationActive,
                              !listener.holding else { return }
                    } else if task.verifiedSwitch == nil {
                        turn.showResult = false
                    }
                } else {
                    turn.guidanceFailed = true
                }
                if task.requestedMedia != nil {
                    task.finishDemonstration("I couldn't verify the control on screen, so I didn't save the requested capture.")
                }
            }
            listener.speakComputerResult(task, markVisible: ink.visible)
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            turn.showResult = false
        }
        .onDisappear { ink.hide() }
    }

    private func notice(_ message: String, acknowledge: Bool) -> some View {
        HStack(alignment: .top, spacing: 10) {
            ViewThatFits(in: .vertical) {
                Text(verbatim: message).fixedSize(horizontal: false, vertical: true)
                ScrollView { Text(verbatim: message).textSelection(.enabled) }
            }
            Button(acknowledge ? "Checked" : "Dismiss") {
                guard model.task === task else { return }
                model.dismissTask()
            }.disabled(![.failed, .finished].contains(task.stage))
        }.frame(width: 335).frame(maxHeight: 170).fixedSize(horizontal: false, vertical: true).card()
    }

    private var decision: some View {
        let prompt = task.promptID
        let review = task.plan?.review
        let sharing = review?.kind == .share
        return VStack(alignment: .leading, spacing: 12) {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text(verbatim: task.status).font(.headline)
                    if let review {
                        PlanReviewView(task: task, review: review, conversation: true)
                        ForEach(review.choices.indices, id: \.self) { index in
                            Button {
                                task.respond(.answer, text: String(index + 1), prompt: prompt)
                            } label: { Text(verbatim: review.choices[index]) }
                            .buttonStyle(ActionStyle())
                        }
                    } else {
                        Text(verbatim: task.goal)
                        ForEach(task.actions.indices, id: \.self) { i in
                            Text(verbatim: task.actions[i].name)
                            Text(verbatim: task.actions[i].details)
                        }
                    }
                }.frame(maxWidth: .infinity, alignment: .leading)
            }.frame(maxHeight: 235).fixedSize(horizontal: false, vertical: true)
            HStack {
                Button("Cancel") {
                    if task.stage == .question { task.stop() }
                    else { task.respond(.deny, prompt: prompt) }
                }
                Spacer()
                if task.stage == .question {
                    if compact { Button("Type an answer", action: toggle) }
                } else {
                    Button(sharing ? "Share for planning" : "Confirm action") {
                        task.respond(.approve, prompt: prompt)
                    }.buttonStyle(ActionStyle(main: true))
                }
            }
        }.frame(width: 340).card()
        .disabled(listener.holding || turn.enabledPrompt != prompt)
        .id(prompt)
        .task(id: prompt) {
            // A double-click must never answer two consecutive confirmations.
            do { try await Task.sleep(for: .seconds(max(0.45, NSEvent.doubleClickInterval))) }
            catch { return }
            turn.enabledPrompt = prompt
        }
    }
}
