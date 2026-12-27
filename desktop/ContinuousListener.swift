import AppKit
import Combine

// A separate helper owns only our Hex lease. A task can be waiting for
// approval, working or paused while the user dictates a follow-up.
@MainActor
final class ContinuousListener: ObservableObject {
    enum State: String {
        case off = "Mic off"
        case starting = "Starting voice input…"
        case listening = "Listening"
        case speech = "Hearing speech"
        case transcribing = "Transcribing · wait to speak"
        case pausing = "Pausing…"
        case paused = "Mic paused"
    }

    @Published private(set) var state = State.off
    @Published private(set) var error = ""
    @Published var reply = ""
    var active: Bool { state != .off }
    var holding: Bool { state == .speech || state == .transcribing || state == .pausing }
    var recording: Bool { state == .listening || state == .speech }

    private let bridge: Bridge
    private weak var model: VoiceModel?
    private var indicator: NSStatusItem?

    init(executable: URL? = nil) {
        bridge = Bridge(executable: executable)
    }

    func start(_ model: VoiceModel) {
        guard !active, model.mode == .computer, model.computerMode == .tasks,
              model.idle || model.phase == .task else { return }
        self.model = model
        error = ""
        state = .starting
        if NSApp != nil {
            let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
            item.button?.target = self
            item.button?.action = #selector(stopAll)
            indicator = item
            updateIndicator()
        }
        bridge.start(["op": "listen"]) { [weak self] event in self?.receive(event) }
    }

    private func updateIndicator() {
        indicator?.button?.title = "Flow · " + state.rawValue
        indicator?.button?.toolTip = "Stop listening and stop the current Flow task"
    }

    func stop() {
        bridge.cancel()
        state = .off
        if let indicator { NSStatusBar.system.removeStatusItem(indicator) }
        indicator = nil
    }

    @objc func stopAll() {
        model?.task?.stop()
        stop()
    }

    func pause() {
        guard recording || state == .transcribing else { return }
        state = .pausing
        updateIndicator()
        bridge.send(["op": "pause"])
    }

    func resume() {
        guard state == .paused else { return }
        state = .starting
        updateIndicator()
        bridge.send(["op": "resume"])
    }

    func finishTurn() {
        guard recording else { return }
        state = .transcribing
        updateIndicator()
        bridge.send(["op": "finish"])
    }

    // Only a manual, still-current review can route the displayed text.
    func submit(_ command: FlowTask.Command, _ id: UUID, _ text: String) {
        guard !holding, let task = model?.task, task.promptID == id, reply == text, FlowTask.accepts(text) else { return }
        switch (command, task.stage) {
        case (.answer, .question), (.replan, .working), (.resume, .paused):
            task.respond(command, text: text, prompt: id)
            reply = ""
        default: break
        }
    }

    private func receive(_ event: DesktopEvent) {
        guard let model, model.mode == .computer, model.computerMode == .tasks else { return stop() }
        defer { updateIndicator() }
        switch event.event {
        case .recording:
            if state != .pausing { state = .listening }
        case .transcribing:
            if state != .pausing { state = .transcribing }
        case .paused: state = .paused
        case .progress:
            if event.token == "speech" {
                if state == .listening { state = .speech }
                return
            }
            if event.token == "pauseTask", let task = model.task {
                task.respond(.pause, prompt: task.promptID)
            } else if state != .pausing, let text = event.text, !text.isEmpty {
                let existing = model.idle ? model.text : reply
                let combined = existing.isEmpty ? text : existing + " " + text
                guard FlowTask.accepts(combined) else {
                    error = "The draft is full. The last turn was skipped. Edit it before listening again."
                    return stop()
                }
                if model.idle { model.draft = combined }
                else if model.phase == .task { reply = combined }
            }
            if state != .pausing { state = .starting }
        case .result:
            if event.token == "stopTask" { stopAll() } else { stop() }
        case .cancelled: stop()
        case .error:
            error = event.text ?? "Voice input failed."
            stop()
        default:
            error = "Unexpected listening response."
            stop()
        }
    }
}
