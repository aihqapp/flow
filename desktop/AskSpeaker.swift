import AVFoundation
import Combine

// A replay can have the same answer ID and text as an interrupted utterance.
// Pass only this chunk's immutable token and events across the delegate boundary.
final class AskUtterance: AVSpeechUtterance {
    let token = UUID()
}

enum AskSpeechEvent { case started, word(NSRange), skipped, finished, cancelled }

@MainActor
protocol AskSpeechOutput: AnyObject {
    var onEvent: ((UUID, AskSpeechEvent) -> Void)? { get set }
    func prepareReply()
    var prefersShortChunks: Bool { get }
    func speak(_ utterance: AskUtterance)
    func pause() -> Bool
    func resume() -> Bool
    func stop()
}

extension AskSpeechOutput {
    func prepareReply() {}
    var prefersShortChunks: Bool { false }
}

@MainActor
private final class MacSpeechOutput: NSObject, AskSpeechOutput, AVSpeechSynthesizerDelegate {
    var onEvent: ((UUID, AskSpeechEvent) -> Void)?
    private lazy var synthesizer: AVSpeechSynthesizer = {
        let synth = AVSpeechSynthesizer()
        synth.delegate = self
        return synth
    }()

    func speak(_ utterance: AskUtterance) { synthesizer.speak(utterance) }
    func pause() -> Bool { synthesizer.pauseSpeaking(at: .immediate) }
    func resume() -> Bool { synthesizer.continueSpeaking() }
    func stop() { synthesizer.stopSpeaking(at: .immediate) }

    private nonisolated func deliver(_ event: AskSpeechEvent, for utterance: AVSpeechUtterance) {
        guard let token = (utterance as? AskUtterance)?.token else { return }
        DispatchQueue.main.async { [weak self] in self?.onEvent?(token, event) }
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance) {
        deliver(.started, for: utterance)
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer,
                                       willSpeakRangeOfSpeechString range: NSRange,
                                       utterance: AVSpeechUtterance) {
        deliver(.word(range), for: utterance)
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        deliver(.finished, for: utterance)
    }

    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        deliver(.cancelled, for: utterance)
    }
}

@MainActor
final class AskSpeaker: ObservableObject {
    @Published private(set) var speakingID: UUID?
    private(set) var currentLine: Int?
    private(set) var isPaused = false
    var onPosition: ((Int?, Bool) -> Void)?
    var onSpokenRange: ((String) -> Void)?
    private let output: any AskSpeechOutput
    private var current: AskUtterance?
    private var awaitingStart: Task<Void, Never>?
    private var completion: ((Bool) -> Void)?
    // The synthesizer reports UTF-16 ranges relative to each chunk.
    private var text = ""
    private var starts = [Int]()
    private var chunkStart = 0
    private var completedChunk = false
    private var wordStart = 0
    private var remaining: Substring = ""

    convenience init(selection: @escaping @MainActor () -> String = { ReplyVoice.selected }) {
        self.init(output: ReplySpeechOutput(apple: MacSpeechOutput(), kanti: KantiSpeech(), selection: selection))
    }

    init(output: any AskSpeechOutput) {
        self.output = output
        output.onEvent = { [weak self] token, event in
            guard let self, let utterance = self.current, utterance.token == token else { return }
            if self.isPaused {
                // A voice can end at the same instant a pause is accepted.
                // Resume from our bookmark instead of advancing the queue.
                switch event {
                case .finished, .skipped, .cancelled: self.current = nil
                default: break
                }
                return
            }
            switch event {
            case .started:
                self.awaitingStart?.cancel()
                self.awaitingStart = nil
            case .word(let range):
                guard let word = Range(range, in: utterance.speechString) else { return }
                self.move(to: self.chunkStart + range.location)
                self.onSpokenRange?(String(utterance.speechString[word]))
            case .skipped:
                self.awaitingStart?.cancel()
                self.awaitingStart = nil
                self.speakNext()
            case .finished where self.awaitingStart == nil:
                self.completedChunk = true
                self.speakNext()
            case .finished, .cancelled:
                self.finish(false)
            }
        }
    }

    func speak(_ text: String, id: UUID, finished: @escaping (Bool) -> Void) {
        speak([text], id: id, finished: finished)
    }

    func speak(_ lines: [String], id: UUID, from line: Int = 1, lastSentence: Bool = false,
               finished: @escaping (Bool) -> Void) {
        stop()
        guard line > 0, line <= lines.count else { return finished(false) }
        output.prepareReply()
        text = lines.joined(separator: "\n")
        var offset = 0
        starts = lines.map { passage in
            defer { offset += passage.utf16.count + 1 }
            return offset
        }
        completion = finished
        speakingID = id
        let start = starts[line - 1]
        let position = lastSentence ? sentence(in: line, at: Int.max) : start
        seek(position)
    }

    private func move(to offset: Int) {
        wordStart = offset
        var line = currentLine ?? 1
        while line < starts.count && starts[line] <= offset { line += 1 }
        if currentLine != line {
            currentLine = line
            onPosition?(line, isPaused)
        }
    }

    private func sentence(in line: Int, at offset: Int) -> Int {
        var start = starts[line - 1]
        let end = line < starts.count ? starts[line] - 1 : text.utf16.count
        let range = String.Index(utf16Offset: start, in: text)..<String.Index(utf16Offset: end, in: text)
        text.enumerateSubstrings(in: range, options: [.bySentences, .substringNotRequired]) { _, range, _, stop in
            let location = range.lowerBound.utf16Offset(in: self.text)
            if location > offset { stop = true } else { start = location }
        }
        return start
    }

    private func seek(_ offset: Int) {
        interrupt()
        completedChunk = false
        remaining = text[String.Index(utf16Offset: offset, in: text)...]
        currentLine = nil
        isPaused = false
        speakNext()
    }

    @discardableResult func pause() -> Bool {
        guard speakingID != nil, !isPaused else { return false }
        isPaused = true
        if awaitingStart != nil || !output.pause() { interrupt() }
        onPosition?(currentLine, true)
        return true
    }

    @discardableResult func resume() -> Bool {
        guard isPaused else { return false }
        if current != nil && output.resume() {
            isPaused = false
            onPosition?(currentLine, false)
        } else {
            seek(wordStart)
        }
        return true
    }

    @discardableResult func repeatSentence() -> Bool {
        guard let currentLine else { return false }
        seek(sentence(in: currentLine, at: wordStart))
        return true
    }

    // Keep only one utterance in the system queue. Prefer a word boundary,
    // falling back to whole graphemes for long URLs or unspaced languages.
    private func speakNext() {
        remaining = remaining.drop(while: \.isWhitespace)
        guard !remaining.isEmpty else { return finish(completedChunk) }
        var end = remaining.startIndex
        var wordBreak: String.Index?
        // Kanti has a bounded phoneme buffer and no native word callbacks.
        // Keep its queue short, with line and sentence boundaries intact.
        let short = output.prefersShortChunks
        let limit = short ? 160 : 1_000
        var units = 0
        var afterPunctuation = false
        for character in remaining {
            units += character.utf16.count
            guard units <= limit else { break }
            remaining.formIndex(after: &end)
            if character.isWhitespace {
                wordBreak = end
                if short && (character.isNewline || afterPunctuation) { break }
            }
            afterPunctuation = short && ".!?".contains(character)
        }
        guard end != remaining.startIndex else { return finish(false) }
        if end != remaining.endIndex, let wordBreak { end = wordBreak }
        chunkStart = remaining.startIndex.utf16Offset(in: text)
        let utterance = AskUtterance(string: String(remaining[..<end]))
        remaining = remaining[end...]
        current = utterance
        move(to: chunkStart)
        // AVSpeechSynthesizer has no error callback if playback never starts.
        // Fail closed so an unavailable voice cannot reopen the microphone.
        awaitingStart = Task { [weak self, token = utterance.token] in
            do { try await Task.sleep(for: .seconds(10)) } catch { return }
            guard !Task.isCancelled, let self, self.current?.token == token else { return }
            self.stop()
        }
        output.speak(utterance)
    }

    private func interrupt() {
        awaitingStart?.cancel()
        awaitingStart = nil
        guard current != nil else { return }
        current = nil
        output.stop()
    }

    func stop() {
        guard speakingID != nil else { return }
        interrupt()
        finish(false)
    }

    private func finish(_ success: Bool) {
        let callback = completion
        awaitingStart?.cancel()
        awaitingStart = nil
        current = nil
        remaining = ""
        text = ""
        starts = []
        currentLine = nil
        isPaused = false
        completion = nil
        speakingID = nil
        onPosition?(nil, false)
        callback?(success)
    }
}
