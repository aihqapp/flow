import Foundation

// An onset can only pause work. The echo-cancelled Silero stream decides
// whether there was enough speech to submit to the bundled recognizer.
private struct ComputerActivity {
    var rate = 0
    var samples = 0
    var latest = 0
    private var energy: Float = 0
    private var count = 0

    mutating func observe(_ block: [Float]) -> Bool {
        let threshold: Float = 125.0 / 32768.0
        var active = false
        for x in block {
            energy += x * x
            count += 1
            samples += 1
            if count * 100 < rate { continue }
            if energy > Float(count) * threshold * threshold {
                latest = samples
                active = true
            }
            energy = 0
            count = 0
        }
        return active
    }
}

// Learn the speaker's pauses within this utterance. An onset always
// interrupts immediately, even when the end detector is waiting longer.
struct TurnSilence {
    private var gap = 0
    private var voiced = 0
    private var longestPause = 0

    mutating func observe(samples: Int, rate: Int, speech: Bool) -> Int {
        if speech {
            if voiced >= rate / 8 { longestPause = max(longestPause, gap) }
            gap = 0
            voiced += samples
        } else if voiced > 0 {
            gap += samples
        }
        let floor = voiced > rate * 3 ? 640 : 500
        return min(900, max(floor, longestPause * 1000 / rate + 160))
    }
}

@MainActor
final class ComputerSpeech {
    enum Event: Equatable {
        case ready, activity, speech, transcribing, transcript(String), quiet, unavailable
    }
    enum Frame {
        case tap([Float], Int)
        case classified([Float], Int, Bool)
        case unavailable
    }
    typealias Source = (String?, Bool, @escaping @MainActor (Frame) -> Void) -> (() -> Void)?

    private let bridge: Bridge
    private let source: Source
    private var close: (() -> Void)?
    private var receive: ((Event) -> Void)?
    private var session: UUID?
    private var pending: UUID?
    private var watchdog: Task<Void, Never>?
    private var lastFrame = ContinuousClock.now
    private var audio = InterruptionAudio()
    private var meter = ComputerActivity()
    private var silence = TurnSilence()
    private var classified = 0
    private var active = false

    // Count only VAD-positive samples captured after playback was cut
    // and its short acoustic tail. Queued classifier frames can predate
    // the cut, so use the tap's sample clock at onset as the boundary.
    private var tailEnd = 0
    private var voicedAfterTail = 0
    var sustainedAfterCut: Bool {
        meter.rate > 0 && voicedAfterTail >= meter.rate / 8
    }

    // Empty only idle pre-roll. Never truncate a turn in progress.
    func discardPlaybackTail() -> Bool {
        guard !active, pending == nil, !audio.possibleSpeech, !audio.triggered else { return false }
        audio = InterruptionAudio()
        silence = TurnSilence()
        return true
    }

    init(executable: URL? = nil, source: Source? = nil) {
        bridge = Bridge(executable: executable)
        self.source = source ?? Self.open
    }

    private static func open(_ device: String?, _ avoidBluetooth: Bool,
                             _ send: @escaping @MainActor (Frame) -> Void) -> (() -> Void)? {
        #if FLOW_VOICE_INPUT
        guard let uid = VoiceCapture.deviceID(device, avoidBluetooth: avoidBluetooth) else { return nil }
        let capture = VoiceCapture(tap: { send(.tap($0, $1)) },
                                   frame: { send(.classified($0, $1, $2)) },
                                   failure: { send(.unavailable) })
        capture.open(uid)
        return { capture.close() }
        #else
        return nil
        #endif
    }

    func start(device: String?, avoidBluetooth: Bool, receive: @escaping (Event) -> Void) -> Bool {
        guard session == nil else { return false }
        let id = UUID()
        session = id
        self.receive = receive
        lastFrame = .now
        guard let end = source(device, avoidBluetooth, { [weak self] frame in
            guard let self, self.session == id else { return }
            self.push(frame, id: id)
        }) else {
            stop()
            return false
        }
        guard session == id else { end(); return false }
        close = end
        watchdog = Task { [weak self] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(1)) } catch { return }
                guard let self, self.session == id else { return }
                let seconds = self.classified == 0 ? 8 : 3
                if self.lastFrame.duration(to: .now) >= .seconds(seconds) { return self.fail() }
            }
        }
        return true
    }

    func stop() {
        session = nil
        receive = nil
        watchdog?.cancel()
        watchdog = nil
        pending = nil
        bridge.cancel()
        close?()
        close = nil
        meter = ComputerActivity()
        silence = TurnSilence()
        audio = InterruptionAudio()
        classified = 0
        active = false
    }

    deinit {
        watchdog?.cancel()
        close?()
    }

    private func fail() {
        let callback = receive
        stop()
        callback?(.unavailable)
    }

    private func onset() {
        guard !active else { return }
        active = true
        tailEnd = meter.samples + meter.rate * 240 / 1000
        voicedAfterTail = 0
        if pending != nil {
            pending = nil
            bridge.cancel()
        }
        receive?(.activity)
    }

    private func push(_ frame: Frame, id: UUID) {
        switch frame {
        case .unavailable:
            fail()
        case let .tap(block, rate):
            guard (8_000...192_000).contains(rate), meter.rate == 0 || rate == meter.rate,
                  !block.isEmpty, block.allSatisfy(\.isFinite) else { return fail() }
            if meter.rate == 0 {
                meter.rate = rate
                receive?(.ready)
                guard session == id else { return }
            }
            if meter.observe(block) { onset() }
        case let .classified(block, rate, speech):
            guard rate > 0, rate == meter.rate, !block.isEmpty, block.allSatisfy(\.isFinite),
                  classified + block.count <= meter.samples else { return fail() }
            classified += block.count
            lastFrame = .now
            if speech {
                meter.latest = max(meter.latest, classified)
                onset()
                voicedAfterTail += min(block.count, max(0, classified - tailEnd))
                guard session == id else { return }
            }
            let before = audio.triggered
            let pause = silence.observe(samples: block.count, rate: rate, speech: speech)
            let ended = audio.append(block, rate: rate, speech: speech, pauseMS: pause)
            if !before && audio.triggered {
                receive?(.speech)
                guard session == id else { return }
            }
            // A hard length limit cannot turn an unfinished phrase into a command.
            guard audio.samples.count < rate * 40 else { return fail() }
            guard active, classified - meter.latest >= rate / 2 else { return }
            if !audio.triggered {
                active = false
                silence = TurnSilence()
                receive?(.quiet)
            } else if ended {
                guard let pcm = audio.takePCM() else { return fail() }
                active = false
                silence = TurnSilence()
                transcribe(pcm, session: id)
            }
        }
    }

    private func transcribe(_ pcm: Data, session id: UUID) {
        let token = UUID()
        pending = token
        receive?(.transcribing)
        guard session == id, pending == token else { return }
        bridge.start(["op": "interruption", "pcm": pcm.base64EncodedString()]) { [weak self] event in
            guard let self, self.session == id, self.pending == token else { return }
            self.pending = nil
            guard event.event == .transcript, let text = event.text else { return self.fail() }
            let phrase = text.trimmingCharacters(in: .whitespacesAndNewlines)
            self.receive?(phrase.rangeOfCharacter(from: .alphanumerics) == nil ? .quiet : .transcript(phrase))
        }
    }
}
