import AVFoundation
import SwiftUI

// Installed voice identifiers belong to this Mac, outside synced settings.
@MainActor
enum ReplyVoice {
    static let key = "flow.replyVoice"
    static let kanti = "kanti"
    static let systemLabel = "System default"
    static let kantiLabel = "Kanti Tiny · English"

    static func available() -> [AVSpeechSynthesisVoice] {
        AVSpeechSynthesisVoice.speechVoices().filter {
            $0.identifier.hasPrefix("com.apple.") && !$0.voiceTraits.contains(.isPersonalVoice)
        }
    }

    static func resolve(_ saved: String, installed: [String]) -> String {
        saved == kanti || installed.contains(saved) ? saved : ""
    }

    static var selected: String {
        let saved = UserDefaults.standard.string(forKey: key) ?? ""
        if saved.isEmpty || saved == kanti { return saved }
        return resolve(saved, installed: available().map(\.identifier))
    }

    static func label(_ voice: AVSpeechSynthesisVoice) -> String {
        let language = Locale.current.localizedString(forIdentifier: voice.language) ?? voice.language
        return "\(voice.name) · \(language)"
    }
}

@MainActor
final class ReplyVoicePreview: ObservableObject {
    @Published var choice: String {
        didSet { if choice != oldValue { stop() } }
    }
    @Published private(set) var failed = false
    @Published private var speaker: AskSpeaker?
    var isPlaying: Bool { speaker != nil }
    private let makeSpeaker: (String) -> AskSpeaker

    init(saved: String, makeSpeaker: @escaping (String) -> AskSpeaker) {
        choice = saved
        self.makeSpeaker = makeSpeaker
    }

    func toggle() {
        if isPlaying { return stop() }
        failed = false
        let player = makeSpeaker(choice)
        speaker = player
        let sample = "Here is how your replies will sound in Flow."
        player.speak(sample, id: UUID()) { [weak self, weak player] success in
            guard let self, let player, self.speaker === player else { return }
            self.speaker = nil
            self.failed = !success
        }
    }

    func stop() {
        // Clear the active player before stop delivers its cancellation callback.
        let active = speaker
        speaker = nil
        active?.stop()
        failed = false
    }

    func save(_ persist: (String) -> Void) {
        stop()
        persist(choice)
    }
}

@_cdecl("flow_reply_voice")
@MainActor public func flowReplyVoice() {
    presentSettingsSheet("Reply voice", size: NSSize(width: 480, height: 210)) { close in
        ReplyVoiceSettings(close: close)
    }
}

@MainActor private struct ReplyVoiceSettings: View {
    let close: () -> Void
    @StateObject private var preview = ReplyVoicePreview(
        saved: UserDefaults.standard.string(forKey: ReplyVoice.key) ?? ""
    ) { voice in AskSpeaker(selection: { voice }) }
    private let voices = ReplyVoice.available().sorted { ($0.language, $0.name) < ($1.language, $1.name) }

    var body: some View {
        let saved = preview.choice
        let missing = saved != ReplyVoice.resolve(saved, installed: voices.map(\.identifier))
        VStack(alignment: .leading, spacing: 14) {
            Text("Reply voice").font(.title2.bold())
            Text("Choose how Flow reads replies aloud on this Mac. This won’t change dictation.")
            Picker("Voice", selection: $preview.choice) {
                Text(ReplyVoice.systemLabel).tag("")
                Text(ReplyVoice.kantiLabel).tag(ReplyVoice.kanti)
                if missing {
                    Text("Unavailable · Using system default").tag(saved).disabled(true)
                }
                Section("Apple voices") {
                    ForEach(voices, id: \.identifier) { voice in
                        Text(ReplyVoice.label(voice)).tag(voice.identifier)
                    }
                }
            }
            .accessibilityIdentifier("reply-voice-picker")
            Text("Kanti Tiny speaks English offline. Your choice applies to the next reply.")
                .font(.callout).foregroundStyle(.secondary)
            if preview.failed {
                Text("Couldn’t play the preview. Try another voice.")
                    .font(.callout).foregroundStyle(.red)
            }
            HStack {
                Button(action: preview.toggle) {
                    Label(preview.isPlaying ? "Stop" : "Preview",
                          systemImage: preview.isPlaying ? "stop.fill" : "play.fill")
                }
                .accessibilityIdentifier("reply-voice-preview")
                Spacer()
                Button("Cancel") {
                    preview.stop()
                    close()
                }.keyboardShortcut(.cancelAction)
                Button("Done") {
                    preview.save { UserDefaults.standard.set($0, forKey: ReplyVoice.key) }
                    close()
                }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(20).frame(width: 480).fixedSize(horizontal: false, vertical: true)
        .onDisappear(perform: preview.stop)
    }
}
