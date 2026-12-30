import AVFoundation

/// Pin the setting for one reply, including pauses, seeks and subsequent chunks.
@MainActor
final class ReplySpeechOutput: AskSpeechOutput {
    var onEvent: ((UUID, AskSpeechEvent) -> Void)?
    private let apple: any AskSpeechOutput
    private let kanti: any AskSpeechOutput
    private let selection: @MainActor () -> String
    private var voice: AVSpeechSynthesisVoice?
    private var current: any AskSpeechOutput
    var prefersShortChunks: Bool { current === kanti }

    init(apple: any AskSpeechOutput, kanti: any AskSpeechOutput,
         selection: @escaping @MainActor () -> String) {
        self.apple = apple
        current = apple
        self.kanti = kanti
        self.selection = selection
        apple.onEvent = { [weak self] in self?.onEvent?($0, $1) }
        kanti.onEvent = apple.onEvent
    }

    func prepareReply() {
        let id = selection()
        current = id == ReplyVoice.kanti ? kanti : apple
        voice = id.isEmpty || current === kanti ? nil : AVSpeechSynthesisVoice(identifier: id)
    }

    func speak(_ utterance: AskUtterance) {
        if let voice { utterance.voice = voice }
        current.speak(utterance)
    }

    func stop() { current.stop() }
    func pause() -> Bool { current.pause() }
    func resume() -> Bool { current.resume() }
}
