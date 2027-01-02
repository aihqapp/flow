import Foundation
import AVFoundation
import os

// Supply both the microphone tap and independent VAD decisions. The real
// bridge talks to this executable as a peer. No device or model is opened.
@main
enum ComputerSpeechTests {
    static func peer() throws {
        let request = try JSONSerialization.jsonObject(with: Data((readLine() ?? "").utf8)) as! [String: Any]
        func emit(_ object: [String: Any]) throws {
            FileHandle.standardOutput.write(try JSONSerialization.data(withJSONObject: object) + Data([10]))
        }
        switch request["op"] as? String {
        case "controller": return try emit(["event": "ready", "identity": "fixture"])
        case "providers": return try emit(["event": "providers", "providers": []])
        case "browser":
            let value = request["text"] as! String
            let clearing = value.hasSuffix("clear")
            let row: [String: Any] = ["ordinal": 1, "operation": clearing ? "activate" : "maximize", "classification": "routine",
                "target": "private", "effect": "private", "values": "private", "proof": "private",
                "routine_eligible": true]
            try emit(["event": "review", "kind": "action", "session": "fixture", "revision": 1,
                "expires_in_ms": 10000, "token": "fixture", "scope": "private", "prompt": "test",
                "total": 1, "current": 1, "text": "private", "rows": [row]])
            guard let line = readLine(), line.contains("decide") else { return }
            let outcome = value.hasSuffix("sent") ? "sent" : "verified"
            return try emit(["event": "result", "session": "fixture", "revision": 1, "total": 1,
                "outcome": outcome, "text": clearing ? "Value cleared." : "Window maximized.",
                "receipts": [["ordinal": 1, "outcome": outcome]]])
        default: break
        }
        precondition(request["op"] as? String == "interruption")
        let pcm = Data(base64Encoded: request["pcm"] as! String)!
        precondition(pcm.count.isMultiple(of: 2) && pcm.count <= 40 * 16000 * 2)
        precondition(pcm.count >= 2 * 16000 * 6 / 10)
        let peak = pcm.withUnsafeBytes { $0.bindMemory(to: Int16.self).max() ?? 0 }
        precondition(peak > 0)
        let text = peak < 100 ? " ... " : peak > 5000 ? "Inspect my selection." : "  Check my selection.  "
        var message = try JSONSerialization.data(withJSONObject: ["event": "transcript", "text": text])
        message.append(10)
        FileHandle.standardOutput.write(message)
    }

    @MainActor final class Speaker: AskSpeechOutput {
        var onEvent: ((UUID, AskSpeechEvent) -> Void)?
        var phrases = [AskUtterance]()
        var stops = 0
        func speak(_ utterance: AskUtterance) {
            phrases.append(utterance)
            onEvent?(utterance.token, .started)
        }
        func pause() -> Bool { false }
        func resume() -> Bool { false }
        func stop() { stops += 1 }
    }

    @MainActor static func checkPlayback(_ executable: URL) async throws {
        let domain = "flow.computer.speech.test." + UUID().uuidString
        let defaults = UserDefaults(suiteName: domain)!
        defer { defaults.removePersistentDomain(forName: domain) }
        let targets = Targets(practiceExecutable: URL(fileURLWithPath: "/bin/cat"), runningApps: { [] })
        let model = VoiceModel(executable: executable, defaults: defaults, targets: targets)
        let device = Device()
        let speaker = Speaker()
        let listener = ContinuousListener(executable: executable, speaker: AskSpeaker(output: speaker))
        listener.makeComputerSpeech = { url in
            ComputerSpeech(executable: url, source: { _, _, receive in
                device.open("fixture", true, receive)
            })
        }
        defer { listener.stop(); model.shutdown() }
        model.selectMode(.computer)
        try await wait { model.idle && !model.connecting }
        model.selectSurface(.browser)
        model.beginComputerConversation()
        listener.start(model)
        device.feed(1, 0, voiced: false)
        precondition(listener.state == .listening && listener.spokenReplies)
        model.submitComputerTurn("private verified")
        try await wait { model.task?.stage == .finished }
        let previous = model.task!
        listener.speakComputerResult(previous)
        listener.speakComputerResult(previous)
        precondition(speaker.phrases.count == 1 && speaker.phrases[0].speechString == "The window is maximized.")
        // Mixed playback reaching the recognizer must never create a new task.
        device.feed(4, 0.1, voiced: true)
        precondition(speaker.stops == 1)
        device.feed(16, 0, voiced: false)
        try await wait { listener.state == .listening }
        precondition(model.task === previous)
        model.submitComputerTurn("private sent")
        try await wait { model.task?.stage == .finished }
        listener.speakComputerResult(previous)
        precondition(speaker.phrases.count == 1)
        listener.speakComputerResult(model.task!)
        precondition(speaker.phrases.last?.speechString == "I sent the action. Please check the result.")
        speaker.onEvent?(speaker.phrases[0].token, .finished)
        listener.spokenReplies = false
        precondition(speaker.stops == 2)
        model.submitComputerTurn("yes")
        listener.speakComputerError()
        precondition(speaker.phrases.count == 2)
        listener.spokenReplies = true
        listener.speakComputerError()
        let confirmation = speaker.phrases.last!
        precondition(confirmation.speechString == "Please use the confirmation button on screen.")
        let current = model.task
        speaker.onEvent?(confirmation.token, .finished)
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.transcript("Click private"), model: model)
        precondition(model.task === current)
        listener.speakComputerError()
        speaker.onEvent?(speaker.phrases.last!.token, .finished)
        model.submitComputerTurn("private clear")
        try await wait { model.task?.stage == .finished }
        listener.speakComputerResult(model.task!)
        precondition(speaker.phrases.last?.speechString == "The value is cleared.")
        // A sustained, unrelated utterance after the speaker is cut
        // goes through the ordinary task path exactly once.
        let cleared = model.task!
        device.feed(18, 0.2, voiced: true)
        precondition(speaker.stops == 3)
        device.feed(16, 0, voiced: false)
        try await wait { model.task !== cleared && model.task?.stage == .finished }
        precondition(model.task?.receipts.count == 1)
        let playback: Set<String> = ["the", "window", "is", "maximized"]
        precondition(!ContinuousListener.distinctInterruption("The window is maximized.", playback: playback))
        precondition(!ContinuousListener.distinctInterruption("MAXIMIZED. Open Calendar", playback: playback))
        precondition(!ContinuousListener.distinctInterruption("Yes", playback: playback))
        precondition(ContinuousListener.distinctInterruption("Actually, open Calendar.", playback: playback))
        precondition(ContinuousListener.distinctInterruption("Open the calendar", playback: playback))
        listener.speakComputerResult(model.task!)
        listener.receiveConversation(.activity, model: model)
        listener.receiveConversation(.transcript("Cancel that"), model: model)
        precondition(model.task == nil)
        model.submitComputerTurn("Resume")
        precondition(model.task == nil && model.conversationReply != nil)
        model.endComputerConversation()
        precondition(speaker.stops == 4 && device.closed == 1 && !listener.active)
        precondition(speaker.phrases.allSatisfy { !$0.speechString.contains("private") })
        precondition(ComputerReply.failure("Accessibility private").contains("Accessibility"))
        precondition(ComputerReply.failure("The controller needs macOS Accessibility access.").contains("Privacy and Security"))
        precondition(ComputerReply.failure("The app didn't provide a required Accessibility attribute.").contains("control information"))
        precondition(ComputerReply.failure("I couldn't match the visible window to its Accessibility frame.").contains("visible window"))
        precondition(ComputerReply.failure("Target changed during review. No input sent.").contains("control changed"))
        if ProcessInfo.processInfo.environment["FLOW_TEST_SPEECH_OUTPUT"] == "1" {
            for phrase in [speaker.phrases[0], speaker.phrases.last!, confirmation] {
                try await render(phrase)
            }
        }
        print("Local spoken feedback passed safe templates, verification, mute, overlap, stale task and teardown checks.")
    }

    final class Renderer: NSObject, AVSpeechSynthesizerDelegate {
        let completed = OSAllocatedUnfairLock<UUID?>(initialState: nil)
        func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
            let token = (utterance as? AskUtterance)?.token
            completed.withLock { $0 = token }
        }
    }

    @MainActor static func render(_ phrase: AskUtterance) async throws {
        let synth = AVSpeechSynthesizer()
        let renderer = Renderer()
        synth.delegate = renderer
        let buffers = OSAllocatedUnfairLock(initialState: 0)
        synth.write(phrase) { buffer in
            guard let pcm = buffer as? AVAudioPCMBuffer, pcm.frameLength > 1 else { return }
            let first = pcm.audioBufferList.pointee.mBuffers
            let bytes = UnsafeRawBufferPointer(start: first.mData, count: Int(first.mDataByteSize))
            if bytes.contains(where: { $0 != 0 }) { buffers.withLock { $0 += 1 } }
        }
        defer { synth.stopSpeaking(at: .immediate) }
        // Some macOS voices end with a one-frame buffer. The delegate
        // supplies completion for the exact utterance, like AskSpeaker.
        for _ in 0..<1500 {
            if renderer.completed.withLock({ $0 }) == phrase.token { break }
            try await Task.sleep(for: .milliseconds(10))
        }
        let result = buffers.withLock { $0 }
        precondition(renderer.completed.withLock({ $0 }) == phrase.token && result > 0)
        print("Local synthesis rendered", result, "nonzero buffers in memory.")
    }

    @MainActor
    final class Device {
        var send: (@MainActor (ComputerSpeech.Frame) -> Void)?
        var closed = 0

        func open(_ device: String?, _ avoidBluetooth: Bool,
                  _ receive: @escaping @MainActor (ComputerSpeech.Frame) -> Void) -> (() -> Void)? {
            precondition(device == "fixture" && avoidBluetooth)
            send = receive
            return { self.closed += 1 }
        }

        func feed(_ count: Int, _ value: Float, voiced: Bool, rate: Int = 16000) {
            let block = [Float](repeating: value, count: rate * 32 / 1000)
            for _ in 0..<count {
                send?(.tap(block, rate))
                send?(.classified(block, rate, voiced))
            }
        }
    }

    @MainActor static func wait(_ check: () -> Bool) async throws {
        for _ in 0..<500 {
            if check() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        preconditionFailure("Missing computer speech event")
    }

    @MainActor static func main() async throws {
        if CommandLine.arguments.dropFirst().first == "desktop" { return try peer() }
        let executable = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
        precondition(FlowTask.verifiedNumber("Result is -71.") == -71)
        precondition(FlowTask.verifiedNumber("Result is 71. private") == nil)
        precondition(FlowTask.verifiedNumber("Result is 71.\n") == nil)
        let device = Device()
        let input = ComputerSpeech(executable: executable, source: device.open)
        var events = [ComputerSpeech.Event]()
        func start() {
            events = []
            precondition(input.start(device: "fixture", avoidBluetooth: true) { events.append($0) })
            precondition(!input.start(device: "fixture", avoidBluetooth: true) { _ in preconditionFailure() })
        }
        defer { input.stop() }
        start()
        // One 10 ms burst spanning two hardware blocks pauses immediately.
        // Silero rejects the burst and silence cannot create a transcript.
        let burst = [Float](repeating: 0.1, count: 80)
        device.send?(.tap(burst, 16000))
        precondition(events == [.ready])
        device.send?(.tap(burst, 16000))
        precondition(events == [.ready, .activity])
        device.send?(.classified(burst + burst, 16000, false))
        device.feed(16, 0, voiced: false)
        precondition(events == [.ready, .activity, .quiet])
        events = []
        device.feed(3, 0.1, voiced: true)
        precondition(events == [.activity])
        device.feed(1, 0.1, voiced: true)
        device.feed(15, 0, voiced: false)
        precondition(events == [.activity, .speech])
        // Resumed speech before the quiet boundary invalidates that boundary.
        device.feed(1, 0.1, voiced: true)
        // The observed 480 ms internal pause extends this turn to 640 ms.
        device.feed(19, 0, voiced: false)
        precondition(events == [.activity, .speech])
        device.feed(1, 0, voiced: false)
        precondition(events.last == .transcribing)
        try await wait { events.last == .transcript("Check my selection.") }
        events = []
        // Deliver speech before the bridge can return the previous answer.
        // A soft turn recognized as punctuation must not release stale words.
        device.feed(4, 0.1, voiced: true)
        device.feed(16, 0, voiced: false)
        device.feed(4, 0.001, voiced: true)
        device.feed(16, 0, voiced: false)
        try await wait { events.last == .quiet }
        precondition(events == [.activity, .speech, .transcribing, .activity, .speech, .transcribing, .quiet])
        let previous = device.send
        device.feed(4, 0.1, voiced: true)
        device.feed(16, 0, voiced: false)
        input.stop()
        input.stop()
        precondition(device.closed == 1)
        start()
        previous?(.unavailable)
        previous?(.tap(burst, 16000))
        precondition(events.isEmpty)
        device.feed(4, 0.1, voiced: true, rate: 48000)
        device.feed(16, 0, voiced: false, rate: 48000)
        try await wait { events.last == .transcript("Check my selection.") }
        precondition(events == [.ready, .activity, .speech, .transcribing, .transcript("Check my selection.")])
        // A sample rate change or capture loss always closes the session.
        device.feed(1, 0.1, voiced: true)
        precondition(events.last == .unavailable && device.closed == 2)
        start()
        device.send?(.unavailable)
        precondition(events == [.unavailable] && device.closed == 3)
        start()
        device.send?(.tap([.nan], 16000))
        precondition(events == [.unavailable] && device.closed == 4)
        start()
        device.feed(1250, 0.1, voiced: true)
        precondition(events == [.ready, .activity, .speech, .unavailable] && device.closed == 5)
        let unavailable = ComputerSpeech(source: { _, _, _ in nil })
        precondition(!unavailable.start(device: nil, avoidBluetooth: false) { _ in preconditionFailure() })
        print("Computer speech passed onset, noise, pause, overlap, stale events, resampling and teardown checks.")
        try await checkPlayback(executable)
    }
}
