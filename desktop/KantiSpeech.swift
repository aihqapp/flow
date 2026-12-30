import AVFoundation

/// Scan the 24 kHz prefix only. Keep 5 ms before the first active 2.5 ms
/// window, or the entire signal if no onset is found within 120 ms.
struct KantiLead {
    private var scanned = 0

    mutating func offset(in samples: [Int16]) -> Int? {
        while scanned + 60 <= samples.count {
            let energy = samples[scanned..<(scanned + 60)].reduce(Int64(0)) {
                $0 + Int64($1) * Int64($1)
            }
            if energy >= 60 * 64 * 64 { return max(0, scanned - 120) }
            scanned += 60
            if scanned >= 2880 { return 0 }
        }
        return nil
    }
}

final class KantiRenderer {
    // All upstream model and scratch buffers are process-global.
    private static let queue = DispatchQueue(label: "flow.reply.kanti", qos: .userInitiated)
    private var lead = KantiLead()
    private var pending = [Int16]()
    private var trimmed = false
    private var sentFirst = false
    private let emit: ([Int16], Bool) -> Void

    private init(emit: @escaping ([Int16], Bool) -> Void) { self.emit = emit }

    static func render(_ text: String, skipped: @escaping () -> Void = {},
                       emit: @escaping ([Int16], Bool) -> Void) -> DispatchWorkItem {
        let work = DispatchWorkItem {
            let renderer = KantiRenderer(emit: emit)
            let n = withExtendedLifetime(renderer) {
                kt_say(text, 0x5EED1234, { pcm, count, context in
                    guard let pcm, let context else { return }
                    let stream = Unmanaged<KantiRenderer>.fromOpaque(context).takeUnretainedValue()
                    stream.append(UnsafeBufferPointer(start: pcm, count: Int(count)))
                }, Unmanaged.passUnretained(renderer).toOpaque())
            }
            // kt_say returns -1 when the text yielded no phonemes.
            if n == -1 && !renderer.sentFirst { return skipped() }
            emit(n > 0 ? renderer.pending : [], true)
        }
        queue.async(execute: work)
        return work
    }

    private func append(_ block: UnsafeBufferPointer<Int16>) {
        pending.append(contentsOf: block)
        if !trimmed {
            guard let offset = lead.offset(in: pending) else { return }
            pending.removeFirst(offset)
            trimmed = true
        }
        // Start small, then batch callbacks. Reserve a block for the final
        // dataPlayedBack marker, even on an exact block boundary.
        if pending.count >= (sentFirst ? 2400 : 576) {
            let split = pending.count - 192
            emit(Array(pending.prefix(split)), false)
            pending.removeFirst(split)
            sentFirst = true
        }
    }
}

@MainActor
final class KantiSpeech: AskSpeechOutput {
    var onEvent: ((UUID, AskSpeechEvent) -> Void)?
    private lazy var engine = AVAudioEngine()
    private lazy var player = AVAudioPlayerNode()
    private let format = AVAudioFormat(standardFormatWithSampleRate: 24_000, channels: 1)!
    private var token: UUID?
    private var work: DispatchWorkItem?
    private var progress: Task<Void, Never>?
    private var frames = 0

    func speak(_ utterance: AskUtterance) {
        stop()
        let id = utterance.token
        token = id
        frames = 0
        let text = utterance.speechString
        work = KantiRenderer.render(text, skipped: { [weak self] in
            DispatchQueue.main.async { [weak self] in self?.end(id, .skipped) }
        }) { [weak self] samples, last in
            DispatchQueue.main.async { [weak self] in
                guard let self, self.token == id else { return }
                self.schedule(samples, last: last, id: id, text: text)
            }
        }
    }

    private func schedule(_ samples: [Int16], last: Bool, id: UUID, text: String) {
        let count = AVAudioFrameCount(samples.count)
        guard count > 0, let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: count),
              let channel = buffer.floatChannelData?[0] else { return end(id, .cancelled) }
        buffer.frameLength = count
        for (index, sample) in samples.enumerated() { channel[index] = Float(sample) / 32768 }
        if frames == 0 {
            if player.engine == nil {
                guard engine.outputNode.outputFormat(forBus: 0).channelCount > 0 else { return end(id, .cancelled) }
                engine.attach(player)
                engine.connect(player, to: engine.mainMixerNode, format: format)
            }
            do { try engine.start() } catch { return end(id, .cancelled) }
        }
        if last {
            player.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { [weak self] _ in
                DispatchQueue.main.async { [weak self] in self?.end(id, .finished) }
            }
        } else {
            player.scheduleBuffer(buffer, completionHandler: nil)
        }
        let first = frames == 0
        frames += samples.count
        if first {
            player.play()
            onEvent?(id, .started)
        }
        if last { trackWords(in: text, id: id) }
    }

    // Kanti has no word timestamps. Estimate bookmarks for repeat/echo
    // handling from the player clock, which stops during pause.
    private func trackWords(in text: String, id: UUID) {
        var words = [NSRange]()
        text.enumerateSubstrings(in: text.startIndex..., options: [.byWords, .substringNotRequired]) { _, range, _, _ in
            words.append(NSRange(range, in: text))
        }
        let length = text.utf16.count
        progress = Task { [weak self] in
            var index = 0
            while !Task.isCancelled, index < words.count {
                guard let self, self.token == id else { return }
                if let time = self.player.lastRenderTime, let cursor = self.player.playerTime(forNodeTime: time) {
                    let position = Int(cursor.sampleTime) * length / self.frames
                    while index < words.count && words[index].location <= position {
                        self.onEvent?(id, .word(words[index]))
                        index += 1
                    }
                }
                do { try await Task.sleep(for: .milliseconds(40)) } catch { return }
            }
        }
    }

    private func end(_ id: UUID, _ event: AskSpeechEvent) {
        guard token == id else { return }
        stop()
        onEvent?(id, event)
    }

    func stop() {
        guard token != nil else { return }
        token = nil
        work?.cancel()
        work = nil
        progress?.cancel()
        progress = nil
        if frames > 0 {
            player.stop()
            engine.stop()
        }
    }

    func pause() -> Bool {
        guard player.isPlaying else { return false }
        player.pause()
        return true
    }

    func resume() -> Bool {
        guard token != nil, engine.isRunning, frames > 0 else { return false }
        player.play()
        return true
    }
}
