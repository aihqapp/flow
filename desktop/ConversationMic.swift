import AVFoundation
import CoreAudio
import os

// Silero classifies speech, including quiet speech, independently of volume.
// Retain the onset while confirming sustained voice. Short replies have a
// shorter closing pause than someone explaining a longer thought.
struct InterruptionAudio {
    private(set) var samples = [Float]()
    private(set) var triggered = false
    private var voiced = 0
    var possibleSpeech: Bool { voiced > 0 }
    private var quiet = 0
    private(set) var rate = 0

    mutating func append(_ audio: [Float], rate: Int, speech: Bool, pauseMS: Int? = nil) -> Bool {
        guard rate > 0, !audio.isEmpty else { return false }
        self.rate = rate
        samples.append(contentsOf: audio.prefix(max(0, rate * 40 - samples.count)))
        // The first decision spans 32 ms. Subsequent decisions can arrive
        // in uneven blocks, depending on the device rate and resampler.
        let elapsed = min(audio.count, rate * 128 / 1000)
        if speech {
            voiced += voiced == 0 ? rate * 32 / 1000 : elapsed
            quiet = 0
        } else if triggered {
            quiet += elapsed
        } else {
            voiced = 0
        }
        if !triggered {
            if samples.count > rate / 2 { samples.removeFirst(samples.count - rate / 2) }
            triggered = voiced >= rate * 12 / 100
        }
        let pause = pauseMS ?? (voiced < rate ? 640 : 960)
        return samples.count >= rate * 40 || quiet >= rate * pause / 1000
    }

    // Hand off a complete turn and keep a short overlap for the next one.
    // The overlap is context, never a new VAD decision.
    mutating func takePCM() -> Data? {
        guard triggered, !samples.isEmpty,
              let input = AVAudioFormat(standardFormatWithSampleRate: Double(rate), channels: 1),
              let output = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000, channels: 1, interleaved: true),
              let converter = AVAudioConverter(from: input, to: output),
              let source = AVAudioPCMBuffer(pcmFormat: input, frameCapacity: AVAudioFrameCount(samples.count)),
              let result = AVAudioPCMBuffer(pcmFormat: output, frameCapacity: AVAudioFrameCount(samples.count * 16000 / rate))
        else { return nil }
        source.frameLength = source.frameCapacity
        samples.withUnsafeBufferPointer { source.floatChannelData![0].update(from: $0.baseAddress!, count: $0.count) }
        var sent = false
        let status = converter.convert(to: result, error: nil) { _, flag in
            if sent { flag.pointee = .endOfStream; return nil }
            sent = true
            flag.pointee = .haveData
            return source
        }
        guard status != .error, result.frameLength > 0, let data = result.int16ChannelData else { return nil }
        samples = Array(samples.suffix(rate / 10))
        triggered = false
        voiced = 0
        quiet = 0
        return Data(bytes: data[0], count: Int(result.frameLength) * 2)
    }
}

@MainActor
protocol ConversationInput: AnyObject {
    var hasPendingSpeech: Bool { get }
    var possibleSpeech: Bool { get }
    func start(device: String?, avoidBluetooth: Bool, receive: @escaping (ConversationMic.Event) -> Void) -> Bool
    func stop()
    func finish()
    func limit(to seconds: Int?)
    func retry()
}

// Only active for foreground Voice chat with the Lab enabled.
// Use the bundled, guarded macOS voice-processing graph for echo cancellation.
// Never fall back to an unprocessed mic while the speakers are playing.
@MainActor
final class ConversationMic: ConversationInput {
    enum Event { case ready, speech, finished(Data), quietTimeout, unavailable }
    private var audio = InterruptionAudio()
    var hasPendingSpeech: Bool { audio.triggered }
    var possibleSpeech: Bool { audio.possibleSpeech }
    private var checking = false
    private var endedDuringCheck = false
    private var receive: ((Event) -> Void)?
    private var timeout: Task<Void, Never>?
    #if FLOW_VOICE_INPUT
    private var capture: VoiceCapture?
    #endif

    func start(device: String?, avoidBluetooth: Bool, receive: @escaping (Event) -> Void) -> Bool {
        #if FLOW_VOICE_INPUT
        guard let uid = VoiceCapture.deviceID(device, avoidBluetooth: avoidBluetooth) else { return false }
        self.receive = receive
        let capture = VoiceCapture(frame: { [weak self] block, rate, speech in
            self?.push(block, rate: rate, speech: speech)
        }, failure: { [weak self] in self?.complete(.unavailable) })
        self.capture = capture
        // A device may open successfully but never deliver a usable tap.
        armTimeout(seconds: 8, event: .unavailable)
        capture.open(uid)
        return true
        #else
        return false
        #endif
    }

    fileprivate func push(_ block: [Float], rate: Int, speech: Bool) {
        guard let receive else { return }
        guard (8_000...192_000).contains(rate), audio.rate == 0 || rate == audio.rate else { return complete(.unavailable) }
        let first = audio.rate == 0
        let before = audio.triggered
        let ended = audio.append(block, rate: rate, speech: speech)
        if first {
            timeout?.cancel()
            receive(.ready)
        }
        if checking {
            endedDuringCheck = ended
            return
        }
        if !before && audio.triggered {
            armTimeout(seconds: 42, event: .unavailable)
            receive(.speech)
        }
        if ended { finish() }
    }

    func limit(to seconds: Int?) {
        guard !audio.triggered && !checking else { return }
        armTimeout(seconds: seconds, event: .quietTimeout)
    }

    private func armTimeout(seconds: Int?, event: Event) {
        timeout?.cancel()
        guard let seconds else { return }
        timeout = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(seconds)) } catch { return }
            self?.complete(event)
        }
    }

    func finish() {
        guard !checking else { return }
        guard audio.triggered else { return complete(.quietTimeout) }
        guard let pcm = audio.takePCM() else { return complete(.unavailable) }
        // Keep capturing until recognition confirms real words. Otherwise
        // the beginning of speech during a noise check would be lost.
        checking = true
        endedDuringCheck = false
        timeout?.cancel()
        receive?(.finished(pcm))
    }

    func retry() {
        guard checking else { return }
        checking = false
        if audio.triggered {
            armTimeout(seconds: 42, event: .unavailable)
            receive?(.speech)
            if endedDuringCheck { finish() }
        }
    }

    fileprivate func complete(_ event: Event) {
        let callback = receive
        stop()
        callback?(event)
    }

    func stop() {
        receive = nil
        timeout?.cancel()
        checking = false
        endedDuringCheck = false
        #if FLOW_VOICE_INPUT
        capture?.close()
        capture = nil
        #endif
        audio = InterruptionAudio()
    }

    deinit {
        #if FLOW_VOICE_INPUT
        capture?.close()
        #endif
    }
}

#if FLOW_VOICE_INPUT
// Opening a duplex device can block while Core Audio configures its streams.
// Serialize graph lifetimes off the main thread, including quick pause/resume.
// The queued close retains the callback context until the tap gate is shut.
final class VoiceCapture: @unchecked Sendable {
    private static let queue = DispatchQueue(label: "app.aihq.flow.voice.playback-input", qos: .userInitiated)
    private let cancelled = OSAllocatedUnfairLock(initialState: false)
    private var handle: UnsafeMutableRawPointer?
    private var detector: UnsafeMutableRawPointer?
    private var pending = [Float]()
    private let tap: (@MainActor ([Float], Int) -> Void)?
    private let frame: @MainActor ([Float], Int, Bool) -> Void
    private let failure: @MainActor () -> Void

    init(tap: (@MainActor ([Float], Int) -> Void)? = nil,
         frame: @escaping @MainActor ([Float], Int, Bool) -> Void,
         failure: @escaping @MainActor () -> Void) {
        self.tap = tap
        self.frame = frame
        self.failure = failure
    }

    @MainActor static func deviceID(_ device: String?, avoidBluetooth: Bool) -> String? {
        guard AVCaptureDevice.authorizationStatus(for: .audio) == .authorized else { return nil }
        let inputs = AVCaptureDevice.DiscoverySession(deviceTypes: [.microphone], mediaType: .audio, position: .unspecified).devices
        var mic = AVCaptureDevice.default(for: .audio)
        if let device {
            mic = inputs.first { $0.localizedName == device || $0.uniqueID == device }
        } else if avoidBluetooth, let current = mic,
                  [kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE].contains(UInt32(current.transportType)) {
            mic = inputs.first { UInt32($0.transportType) == kAudioDeviceTransportTypeBuiltIn }
        }
        return mic?.uniqueID
    }

    func open(_ uid: String) {
        Self.queue.async { [self] in
            guard !cancelled.withLock({ $0 }) else { return }
            detector = flow_vad_open()
            guard detector != nil else { failed(); return }
            guard !cancelled.withLock({ $0 }) else { return }
            var rate = 0.0
            var channels: UInt32 = 0
            handle = hex_voice_processing_start(uid, { ptr, buffer, count, _, hz in
                guard let ptr, let buffer, count > 0 else { return }
                let input = Unmanaged<VoiceCapture>.fromOpaque(ptr).takeUnretainedValue()
                let block = Array(UnsafeBufferPointer(start: buffer, count: count))
                input.deliver(block, rate: Int(hz))
            }, { ptr in
                guard let ptr else { return }
                Unmanaged<VoiceCapture>.fromOpaque(ptr).takeUnretainedValue().failed()
            }, Unmanaged.passUnretained(self).toOpaque(), &rate, &channels, nil)
            // Pause or a focus change may have happened during configuration.
            // The queued close will release this graph without starting it.
            guard !cancelled.withLock({ $0 }) else { return }
            guard let handle, hex_voice_processing_begin(handle, nil) == 0 else {
                hex_voice_processing_stop(self.handle)
                self.handle = nil
                failed()
                return
            }
        }
    }

    private func deliver(_ block: [Float], rate: Int) {
        Self.queue.async { [self] in
            guard handle != nil, let detector, !cancelled.withLock({ $0 }) else { return }
            // Computer Use may pause an action before a full VAD frame is available.
            if let tap { DispatchQueue.main.async { tap(block, rate) } }
            // A hardware tap can span several Silero frames. Keep every
            // source sample, including partial frames, until it is scored.
            for start in stride(from: 0, to: block.count, by: 512) {
                let part = block[start..<min(start + 512, block.count)]
                let score = part.withUnsafeBufferPointer {
                    flow_vad_feed(detector, $0.baseAddress, $0.count, UInt32(rate))
                }
                pending.append(contentsOf: part)
                guard pending.count <= rate / 2 else { failed(); return }
                if score == 2 { continue }
                guard score == 0 || score == 1 else { failed(); return }
                let frame = pending
                pending = []
                DispatchQueue.main.async { [frameHandler = self.frame] in frameHandler(frame, rate, score == 1) }
            }
        }
    }

    private func failed() {
        // A failed detector cannot accept another feed while the main
        // actor is handling the error and scheduling teardown.
        cancelled.withLock { $0 = true }
        DispatchQueue.main.async { [failure] in failure() }
    }

    func close() {
        cancelled.withLock { $0 = true }
        Self.queue.async { [self] in
            hex_voice_processing_stop(handle)
            handle = nil
            if let detector { flow_vad_close(detector); self.detector = nil }
            pending = []
        }
    }
}
#endif
