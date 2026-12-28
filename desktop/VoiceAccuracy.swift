import SwiftUI

// The reference is fixed, so repeated measurements have the same denominator.
// Score each sentence separately. A missed boundary must not count as a match
// in the following sentence.
enum AccuracyReading {
    static let sentences = [
        "Could you review my changes before the meeting on Thursday?",
        "Please send the updated project plan to Maya this afternoon.",
        "The deployment finished early, so we can start testing the dashboard.",
        "I found a small issue in the latest version of the app.",
        "Let's check the calendar and pick a time for our next design review.",
    ]

    static func words(_ text: String) -> [String] {
        text.lowercased().replacingOccurrences(of: "’", with: "'")
            .split { !$0.isLetter && !$0.isNumber && $0 != "'" }
            .map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "'")) }
            .filter { !$0.isEmpty }
    }

    static let reference = sentences.map(words)
    static let count = reference.reduce(0) { $0 + $1.count }

    // Word edit distance. An insertion, deletion or substitution costs one.
    static func errors(_ expected: [String], _ actual: [String]) -> Int {
        var previous = Array(0...expected.count)
        for (i, word) in actual.enumerated() {
            var next = [i + 1]
            for (j, reference) in expected.enumerated() {
                next.append(min(next[j] + 1, previous[j + 1] + 1,
                                previous[j] + (word == reference ? 0 : 1)))
            }
            previous = next
        }
        return previous[expected.count]
    }

    static func percent(errors: Int) -> Int {
        max(0, Int((100 * (1 - Double(errors) / Double(count))).rounded()))
    }
}

@MainActor
final class VoiceAccuracy: ObservableObject {
    enum Phase: Equatable {
        case ready, starting, recording, transcribing
        case review(String, errors: Int)
        case complete(Int)
    }

    @Published private(set) var phase = Phase.ready
    @Published private(set) var index = 0
    @Published private(set) var message = ""
    private(set) var errors = 0
    private let bridge: Bridge
    private let save: (Int) throws -> Void
    private var timeout: Task<Void, Never>?

    init(executable: URL? = nil, save: @escaping (Int) throws -> Void) {
        bridge = Bridge(executable: executable)
        self.save = save
    }

    var last: Bool { index == AccuracyReading.sentences.count - 1 }

    // Use the same private service capture as an Ask voice draft. No global
    // hotkey, paste, History entry or usage event is involved.
    func record() {
        switch phase {
        case .ready, .review: break
        default: return
        }
        message = ""
        phase = .starting
        bridge.start(["op": "record"]) { [weak self] event in
            guard let self else { return }
            switch event.event {
            case .recording:
                self.phase = .recording
                self.timeout = Task { [weak self] in
                    do { try await Task.sleep(for: .seconds(30)) } catch { return }
                    self?.finish()
                }
            case .transcribing:
                self.phase = .transcribing
            case .transcript:
                self.timeout?.cancel()
                let text = event.text ?? ""
                let words = AccuracyReading.words(text)
                if words.isEmpty {
                    self.phase = .ready
                    self.message = "No words detected. Try reading this sentence again."
                } else {
                    let errors = AccuracyReading.errors(AccuracyReading.reference[self.index], words)
                    self.phase = .review(text, errors: errors)
                }
            default:
                self.cancel()
                self.message = event.text ?? "Recording stopped. Check your microphone and try again."
            }
        }
    }

    func finish() {
        guard phase == .recording else { return }
        timeout?.cancel()
        phase = .transcribing
        bridge.send(["op": "finish"])
    }

    func cancel() {
        timeout?.cancel()
        bridge.cancel()
        index = 0
        errors = 0
        message = ""
        phase = .ready
    }

    func accept() {
        guard case let .review(_, missed) = phase else { return }
        if last {
            let percent = AccuracyReading.percent(errors: errors + missed)
            do {
                try save(percent)
            } catch {
                message = "Couldn’t save this score. Try again or close to discard it."
                return
            }
            errors += missed
            phase = .complete(percent)
        } else {
            errors += missed
            index += 1
            phase = .ready
        }
        message = ""
    }
}

private struct AccuracyView: View {
    @ObservedObject var model: VoiceAccuracy
    let previous: AccuracyResult?
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            HStack {
                Label("Voice accuracy", systemImage: "waveform").font(.title2.bold())
                Spacer()
                Text("Sentence \(model.index + 1) of \(AccuracyReading.sentences.count)")
                    .foregroundStyle(.secondary).monospacedDigit()
            }
            if let previous {
                Text("Previous reading · \(previous.percent)%").foregroundStyle(.secondary)
            }
            ProgressView(value: progress).tint(.green)
            if case .complete(let percent) = model.phase {
                Text("\(percent)%").font(.system(size: 48, weight: .medium, design: .serif))
                Text(model.errors == 1
                     ? "1 word error across \(AccuracyReading.count) reference words."
                     : "\(model.errors) word errors across \(AccuracyReading.count) reference words.")
                Text("This score measures this reading only. Each added, missed or replaced word counts as one error.")
                    .foregroundStyle(.secondary)
            } else {
                Text(AccuracyReading.sentences[model.index])
                    .font(.title2).lineSpacing(3).frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16).background(.quaternary, in: RoundedRectangle(cornerRadius: 12))
                switch model.phase {
                case .review(let text, let errors):
                    Text(errors == 1 ? "Heard · 1 word error" : "Heard · \(errors) word errors")
                        .font(.headline)
                    Text(text).lineLimit(4)
                case .recording:
                    Label("Listening… Read the sentence aloud, then click Stop.", systemImage: "mic.fill")
                        .foregroundStyle(.green)
                case .starting, .transcribing:
                    HStack {
                        ProgressView().controlSize(.small)
                        Text(model.phase == .starting ? "Starting microphone…" : "Checking your words…")
                    }
                default:
                    Text("Click Record and read the sentence aloud in English. Use the on-screen buttons for this test.")
                }
                Text("Test audio and text stay out of History. Google sync saves your score when connected.")
                    .font(.callout).foregroundStyle(.secondary)
            }
            if !model.message.isEmpty { Text(model.message).foregroundStyle(.red) }
            HStack {
                if case .complete = model.phase {
                    Spacer()
                    Button("Done", action: close).keyboardShortcut(.defaultAction)
                } else {
                    Button("Cancel", action: close).keyboardShortcut(.cancelAction)
                    Spacer()
                    switch model.phase {
                    case .ready:
                        Button("Record", action: model.record).keyboardShortcut(.defaultAction)
                    case .recording:
                        Button("Stop", action: model.finish).keyboardShortcut(.defaultAction)
                    case .review:
                        Button("Try again", action: model.record)
                        Button(model.last ? "Save score" : "Next sentence", action: model.accept)
                            .keyboardShortcut(.defaultAction)
                    default: EmptyView()
                    }
                }
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(24).frame(width: 500)
    }

    private var progress: Double {
        if case .complete = model.phase { return 1 }
        return Double(model.index) / Double(AccuracyReading.sentences.count)
    }
}

@_cdecl("flow_voice_accuracy")
@MainActor public func flowVoiceAccuracy() {
    guard let parent = NSApp.keyWindow ?? NSApp.mainWindow, parent.attachedSheet == nil else { return }
    let model = VoiceAccuracy { try FlowMetrics.saveAccuracy(percent: $0) }
    let sheet = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 500, height: 320),
                         styleMask: [.titled], backing: .buffered, defer: false)
    sheet.isReleasedWhenClosed = false
    sheet.title = "Voice accuracy"
    let previous = try? FlowMetrics.summary(store: .current, day: 0).accuracy
    let host = NSHostingView(rootView: AccuracyView(model: model, previous: previous) { [weak sheet] in
        guard let sheet, let parent = sheet.sheetParent else { return }
        model.cancel()
        parent.endSheet(sheet)
    })
    host.sizingOptions = [.preferredContentSize, .minSize, .maxSize]
    sheet.contentView = host
    parent.beginSheet(sheet) { _ in
        model.cancel()
        sheet.contentView = nil
    }
}
