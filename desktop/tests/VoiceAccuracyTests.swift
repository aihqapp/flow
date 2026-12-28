import Foundation

@main
enum VoiceAccuracyTests {
    // The test executable doubles as the capture helper. Every input and
    // transcript is synthetic, and the save closure never touches user data.
    static func fixture() throws {
        func emit(_ event: [String: String]) throws {
            var data = try JSONEncoder().encode(event)
            data.append(10)
            FileHandle.standardOutput.write(data)
        }
        guard readLine() == #"{"op":"record"}"# else { return }
        try emit(["event": "recording"])
        guard readLine() == #"{"op":"finish"}"# else { return }
        try emit(["event": "transcribing"])
        if let text = ProcessInfo.processInfo.environment["FLOW_ACCURACY_FIXTURE"] {
            try emit(["event": "transcript", "text": text])
        } else {
            try emit(["event": "error", "text": "Microphone busy"])
        }
    }

    @MainActor
    static func waitFor(_ ready: () -> Bool) async throws {
        for _ in 0..<300 {
            if ready() { return }
            try await Task.sleep(for: .milliseconds(10))
        }
        fatalError("Capture fixture timed out")
    }

    @MainActor
    static func main() async throws {
        if CommandLine.arguments.dropFirst() == ["desktop"] {
            try fixture()
            return
        }
        precondition(AccuracyReading.count == 56)
        precondition(AccuracyReading.words("‘LET’S’ re-check, please!") == ["let's", "re", "check", "please"])
        let ref = ["one", "two", "three"]
        precondition(AccuracyReading.errors(ref, ref) == 0)
        precondition(AccuracyReading.errors(ref, ["one", "too", "three"]) == 1)
        precondition(AccuracyReading.errors(ref, ["one", "three"]) == 1)
        precondition(AccuracyReading.errors(ref, ref + ["four"]) == 1)
        precondition(AccuracyReading.errors(ref, []) == 3)
        precondition(AccuracyReading.percent(errors: 0) == 100)
        precondition(AccuracyReading.percent(errors: 1) == 98)
        precondition(AccuracyReading.percent(errors: 57) == 0)

        var saved: [Int] = []
        var fail = true
        let model = VoiceAccuracy(executable: URL(fileURLWithPath: CommandLine.arguments[0])) { percent in
            if fail { throw CocoaError(.fileWriteNoPermission) }
            saved.append(percent)
        }
        func read(_ text: String?) async throws {
            if let text {
                setenv("FLOW_ACCURACY_FIXTURE", text, 1)
            } else {
                unsetenv("FLOW_ACCURACY_FIXTURE")
            }
            model.record()
            try await waitFor { model.phase == .recording }
            model.finish()
            try await waitFor { model.phase != .transcribing }
        }

        model.record()
        try await waitFor { model.phase == .recording }
        model.cancel()
        precondition(model.phase == .ready && saved.isEmpty)
        try await read(nil)
        precondition(model.phase == .ready && model.message == "Microphone busy")
        try await read("...")
        precondition(model.phase == .ready && !model.message.isEmpty)
        try await read("not even close")
        model.accept()
        precondition(model.index == 1 && model.errors > 0)
        model.cancel()
        precondition(model.index == 0 && model.errors == 0 && saved.isEmpty)
        try await read("repeat this sentence")
        precondition(model.index == 0 && model.errors == 0)
        for (i, sentence) in AccuracyReading.sentences.enumerated() {
            let text = i == 0 ? sentence + " extra" : sentence
            try await read(text)
            precondition(model.phase == .review(text, errors: i == 0 ? 1 : 0))
            model.accept()
            precondition(saved.isEmpty)
        }
        precondition(model.last && !model.message.isEmpty)
        fail = false
        model.accept()
        model.accept()
        precondition(model.phase == .complete(98) && model.errors == 1)
        precondition(saved == [98])
    }
}
