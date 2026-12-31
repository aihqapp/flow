import AVFoundation

@MainActor
final class FakeAskSpeechOutput: AskSpeechOutput {
    var onEvent: ((UUID, AskSpeechEvent) -> Void)?
    var starts = true
    var canPause = true
    private(set) var utterances = [AskUtterance]()
    private(set) var stopCount = 0
    private(set) var pauseCount = 0
    private(set) var resumeCount = 0

    func speak(_ utterance: AskUtterance) {
        utterances.append(utterance)
        if starts { onEvent?(utterance.token, .started) }
    }
    func stop() { stopCount += 1 }
    func pause() -> Bool { pauseCount += 1; return canPause }
    func resume() -> Bool { resumeCount += 1; return true }
    func word(_ word: String, at index: Int? = nil) {
        let item = utterances[index ?? (utterances.count - 1)]
        let range = (item.speechString as NSString).range(of: word)
        precondition(range.location != NSNotFound)
        onEvent?(item.token, .word(range))
    }
    func finish(_ success: Bool, at index: Int? = nil) {
        onEvent?(utterances[index ?? (utterances.count - 1)].token, success ? .finished : .cancelled)
    }
}

@MainActor
enum AskSpeakerTests {
    private static func replyVoice() {
        precondition(ReplyVoice.resolve("missing", installed: []) == "")
        precondition(ReplyVoice.resolve("installed", installed: ["installed"]) == "installed")
        precondition(ReplyVoice.resolve("kanti", installed: []) == "kanti")

        let apple = FakeAskSpeechOutput()
        let kanti = FakeAskSpeechOutput()
        var selected = ""
        let output = ReplySpeechOutput(apple: apple, kanti: kanti, selection: { selected })
        let speaker = AskSpeaker(output: output)
        let id = UUID()
        var results = [Bool]()
        speaker.speak("Default", id: id) { results.append($0) }
        precondition(apple.utterances.count == 1 && kanti.utterances.isEmpty)
        apple.finish(true)

        selected = ReplyVoice.kanti
        speaker.speak(["Hello.", "Next reply."], id: id) { results.append($0) }
        precondition(kanti.utterances.count == 1 && speaker.currentLine == 1)
        selected = ""
        precondition(speaker.pause() && speaker.resume() && kanti.pauseCount == 1)
        kanti.finish(true)
        precondition(kanti.utterances.count == 2 && speaker.currentLine == 2)
        speaker.stop()
        precondition(kanti.stopCount == 1 && results == [true, false])

        let voice = ReplyVoice.available().first
        selected = voice?.identifier ?? ""
        speaker.speak("Back to Apple", id: id) { results.append($0) }
        kanti.finish(true)
        precondition(apple.utterances.count == 2 && speaker.speakingID == id)
        if let voice { precondition(apple.utterances.last?.voice?.identifier == voice.identifier) }
        apple.finish(true)
        precondition(results == [true, false, true])

        selected = ReplyVoice.kanti
        speaker.speak(["✅", "Bluetooth is on."], id: id) { results.append($0) }
        kanti.onEvent?(kanti.utterances.last!.token, .skipped)
        precondition(kanti.utterances.last?.speechString == "Bluetooth is on.")
        kanti.finish(true)
        speaker.speak("✅", id: id) { results.append($0) }
        kanti.onEvent?(kanti.utterances.last!.token, .skipped)
        precondition(results == [true, false, true, true, false])
    }

    private static func replyVoicePreview() {
        let apple = FakeAskSpeechOutput()
        let kanti = FakeAskSpeechOutput()
        var saved = "com.apple.test"
        let preview = ReplyVoicePreview(saved: saved) { choice in
            precondition(choice == "com.apple.test" || choice == ReplyVoice.kanti)
            return AskSpeaker(output: choice == ReplyVoice.kanti ? kanti : apple)
        }
        precondition(preview.choice == saved && !preview.isPlaying && apple.utterances.isEmpty)
        preview.toggle()
        precondition(preview.isPlaying && apple.utterances.count == 1)
        let sample = apple.utterances[0].speechString
        precondition(!sample.isEmpty)
        preview.choice = ReplyVoice.kanti
        precondition(apple.stopCount == 1 && !preview.isPlaying && !preview.failed)
        precondition(kanti.utterances.isEmpty)

        preview.toggle()
        precondition(kanti.utterances.last?.speechString == sample)
        apple.finish(false)
        precondition(preview.isPlaying && !preview.failed)
        preview.toggle()
        precondition(!preview.isPlaying && !preview.failed && kanti.stopCount == 1)

        preview.toggle()
        kanti.finish(false)
        precondition(!preview.isPlaying && preview.failed)
        preview.toggle()
        precondition(preview.isPlaying && !preview.failed)
        kanti.finish(true)
        precondition(!preview.isPlaying && !preview.failed)

        // Dismissal and saving must both stop a preview before its first audio.
        kanti.starts = false
        preview.toggle()
        preview.stop()
        precondition(!preview.isPlaying && !preview.failed && kanti.stopCount == 2)
        preview.toggle()
        preview.save { saved = $0 }
        precondition(saved == ReplyVoice.kanti && !preview.isPlaying && kanti.stopCount == 3)
    }

    private static func streamingPlayback() {
        let installed = ReplyVoice.available().first?.identifier ?? ""
        for initial in [installed, ReplyVoice.kanti] {
            let apple = FakeAskSpeechOutput(), kanti = FakeAskSpeechOutput()
            let active = initial == ReplyVoice.kanti ? kanti : apple
            var selected = initial
            let output = ReplySpeechOutput(apple: apple, kanti: kanti, selection: { selected })
            let speaker = AskSpeaker(output: output)
            let id = UUID()
            var results = [Bool]()
            var words = [String]()
            speaker.onSpokenRange = { words.append($0) }
            let first = "First 🧑‍💻 sentence."
            let second = "Next line."
            let prefix = first + "\n" + second
            func append(_ text: String) {
                speaker.appendSpeech(text, id: id) { _ in preconditionFailure("Premature completion") }
            }

            append(first)
            selected = initial == ReplyVoice.kanti ? installed : ReplyVoice.kanti
            append(prefix)
            append(prefix)
            precondition(active.utterances.count == 1 && speaker.currentLine == 1)
            active.word("sentence")
            active.finish(true)
            precondition(active.utterances.last?.speechString == second && speaker.currentLine == 2)
            active.word("Next")
            active.finish(true)
            active.finish(false)
            precondition(speaker.speakingID == id && words == ["sentence", "Next"])

            // More speech can arrive after the queued prefix has drained.
            append(prefix + " More here.")
            let lines = [first, second + " More here.", "Last part."]
            speaker.finishSpeech(lines, id: id) { results.append($0) }
            precondition(results.isEmpty && active.utterances.count == 3)
            active.word("here")
            precondition(speaker.currentLine == 2 && speaker.pause() && speaker.resume())
            active.finish(true)
            precondition(speaker.currentLine == 3 && speaker.repeatSentence())
            active.finish(false, at: 3)
            precondition(active.utterances.map(\.speechString) == [first, second, "More here.", "Last part.", "Last part."])
            if initial != ReplyVoice.kanti && !installed.isEmpty {
                precondition(active.utterances.allSatisfy { $0.voice?.identifier == installed })
            }
            active.finish(true)
            precondition(results == [true] && speaker.speakingID == nil)
        }
    }

    private static func streamingCompletion() {
        let output = FakeAskSpeechOutput()
        let speaker = AskSpeaker(output: output)
        let id = UUID()
        var results = [Bool]()
        func complete(_ success: Bool) { results.append(success) }
        speaker.appendSpeech("First.", id: id, finished: complete)
        output.finish(true)
        precondition(results.isEmpty)
        speaker.finishSpeech(["First."], id: id, finished: complete)
        precondition(results == [true] && output.utterances.count == 1)

        speaker.appendSpeech("Stopped.", id: id, finished: complete)
        speaker.stop()
        speaker.appendSpeech("Different.", id: id, finished: complete)
        output.finish(true, at: 1)
        precondition(results == [true, false] && speaker.speakingID == id)
        speaker.finishSpeech(["Revised."], id: id, finished: complete)
        precondition(results == [true, false, false] && output.stopCount == 2)
        precondition(output.utterances.count == 3 && speaker.speakingID == nil)

        speaker.appendSpeech("Pending.", id: id, finished: complete)
        output.finish(false)
        precondition(results == [true, false, false, false] && speaker.speakingID == nil)

        speaker.appendSpeech("We saw a cat", id: id, finished: complete)
        output.finish(true)
        speaker.finishSpeech(["We saw a caterpillar today."], id: id, finished: complete)
        precondition(results == [true, false, false, false, false])
        precondition(output.utterances.last?.speechString == "We saw a cat" && speaker.speakingID == nil)
    }

    private static func kantiRendering() {
        var lead = KantiLead()
        let quiet = [Int16](repeating: 0, count: 1_920)
        precondition(lead.offset(in: quiet) == nil)
        precondition(lead.offset(in: quiet + [Int16](repeating: 64, count: 60)) == 1_800)
        var immediate = KantiLead()
        precondition(immediate.offset(in: [Int16](repeating: .min, count: 60)) == 0)
        var silent = KantiLead()
        precondition(silent.offset(in: quiet + quiet) == 0)

        // Render the pinned voice in memory without touching audio hardware.
        var skipped = false
        let silentJob = KantiRenderer.render("✅\n", skipped: { skipped = true }) { _, _ in
            preconditionFailure("Unexpected audio for standalone emoji")
        }
        precondition(silentJob.wait(timeout: .now() + 5) == .success && skipped)

        var samples = [Int16]()
        var chunks = 0
        var finished = false
        let job = KantiRenderer.render("Bluetooth is on.") { block, last in
            precondition(!finished && !block.isEmpty)
            chunks += 1
            samples.append(contentsOf: block)
            finished = last
        }
        precondition(job.wait(timeout: .now() + 5) == .success)
        precondition(finished && chunks > 1 && samples.count == 28_800 - 1_920)
        precondition(samples.prefix(480).contains { abs(Int($0)) > 125 })
    }

    static func run() {
        replyVoice()
        replyVoicePreview()
        streamingPlayback()
        streamingCompletion()
        kantiRendering()
        let output = FakeAskSpeechOutput()
        let speaker = AskSpeaker(output: output)
        let id = UUID()
        var results = [Bool]()
        speaker.speak("First answer", id: id) { results.append($0) }
        precondition(speaker.speakingID == id && results.isEmpty)
        precondition(output.utterances.last?.speechString == "First answer")
        output.finish(true)
        precondition(speaker.speakingID == nil && results == [true])

        // Read in order, preserving complete Unicode characters even inside long words.
        let answer = String(repeating: "A sentence. ", count: 200) + String(repeating: "👩🏽‍🔬", count: 501)
        let first = output.utterances.count
        speaker.speak(answer, id: id) { results.append($0) }
        var parts = [String]()
        while speaker.speakingID != nil {
            precondition(speaker.speakingID == id && results == [true])
            precondition(output.utterances.count == first + parts.count + 1)
            let part = output.utterances.last!.speechString
            precondition(!part.isEmpty && part.utf16.count <= 1_000)
            parts.append(part)
            output.finish(true)
        }
        precondition(parts.first?.last?.isWhitespace == true && parts.joined() == answer)
        precondition(parts.map(\.count).reduce(0, +) == answer.count && results == [true, true])

        // Replay of the same answer must ignore callbacks from the interrupted run.
        results.removeAll()
        let previous = output.utterances.count
        speaker.speak(answer, id: id) { results.append($0) }
        speaker.speak(answer, id: id) { results.append($0) }
        output.finish(false, at: previous)
        output.finish(true, at: previous)
        precondition(speaker.speakingID == id && output.stopCount == 1 && results == [false])
        precondition(output.utterances.count == previous + 2)
        output.finish(true)
        output.finish(false, at: previous + 1)
        precondition(speaker.speakingID == id && results == [false])
        speaker.stop()
        speaker.stop()
        output.finish(true)
        precondition(speaker.speakingID == nil && output.stopCount == 2 && results == [false, false])
        precondition(output.utterances.count == previous + 3)

        results.removeAll()
        speaker.speak(answer, id: id) { results.append($0) }
        output.finish(false)
        output.finish(true)
        precondition(speaker.speakingID == nil && results == [false])
        let count = output.utterances.count
        speaker.speak(" \n\t", id: id) { results.append($0) }
        speaker.speak("a" + String(repeating: "\u{301}", count: 1_100), id: id) { results.append($0) }
        precondition(results == [false, false, false] && speaker.speakingID == nil)
        precondition(output.utterances.count == count)

        output.starts = false
        speaker.speak("Unavailable voice", id: id) { results.append($0) }
        output.finish(true)
        precondition(results.last == false && speaker.speakingID == nil)

        playback()
    }

    private static func playback() {
        let output = FakeAskSpeechOutput()
        let speaker = AskSpeaker(output: output)
        let id = UUID()
        var results = [Bool]()
        var words = [String]()
        var positions = [Int?]()
        speaker.onSpokenRange = { words.append($0) }
        speaker.onPosition = { line, _ in positions.append(line) }
        let lines = ["Heading", "Emoji 🧑‍💻 and labels. Try again.", "Finished. Thanks."]
        speaker.speak(lines, id: id, from: 2) { results.append($0) }
        precondition(speaker.currentLine == 2 && !speaker.isPaused)
        precondition(output.utterances.last?.speechString == lines.dropFirst().joined(separator: "\n"))
        output.word("🧑‍💻")
        output.word("again")
        precondition(speaker.pause() && speaker.isPaused && !speaker.pause())
        precondition(output.pauseCount == 1 && output.stopCount == 0)
        precondition(speaker.resume() && !speaker.isPaused && !speaker.resume())
        precondition(output.resumeCount == 1 && output.utterances.count == 1)
        precondition(speaker.repeatSentence())
        precondition(output.utterances.last?.speechString == "Try again.\nFinished. Thanks.")
        output.word("Thanks", at: 0)
        output.finish(false, at: 0)
        precondition(speaker.currentLine == 2 && words == ["🧑‍💻", "again"])
        output.word("Finished")
        precondition(speaker.currentLine == 3 && words.last == "Finished")
        output.finish(true)
        precondition(results == [true] && positions.contains(3) && speaker.currentLine == nil)
        precondition(!speaker.repeatSentence() && !speaker.resume() && !speaker.pause())

        speaker.speak(lines, id: id, from: 3, lastSentence: true) { results.append($0) }
        precondition(output.utterances.last?.speechString == "Thanks.")
        precondition(speaker.pause())
        speaker.stop()
        output.finish(true)
        precondition(!speaker.isPaused && !speaker.resume() && results == [true, false])

        // Some voices reject a pause at a chunk boundary. Retain the last spoken
        // word so Resume does not restart the answer or open a mic.
        output.canPause = false
        speaker.speak([String(repeating: "Intro. ", count: 150), lines[1]], id: id) { results.append($0) }
        output.finish(true)
        output.word("Try")
        precondition(speaker.currentLine == 2 && speaker.pause())
        output.finish(true)
        precondition(results.count == 2 && speaker.isPaused && speaker.resume())
        precondition(output.utterances.last?.speechString == "Try again.")
        output.finish(true)
        precondition(results == [true, false, true])

        // A finish racing the pause must not count as natural completion,
        // which would open the microphone during a paused answer.
        output.canPause = true
        speaker.speak(lines, id: id) { results.append($0) }
        output.word("labels")
        precondition(speaker.pause())
        output.finish(true)
        precondition(speaker.currentLine == 2 && results.count == 3 && speaker.isPaused)
        precondition(speaker.resume() && output.utterances.last!.speechString.hasPrefix("labels."))
        speaker.stop()
        precondition(results.last == false && positions.last! == nil)

        // An utterance still waiting to start has no native pause position.
        output.starts = false
        speaker.speak(lines, id: id, from: 3) { results.append($0) }
        let old = output.utterances.count - 1
        precondition(speaker.pause())
        output.starts = true
        precondition(speaker.resume() && output.utterances.last?.speechString == lines[2])
        output.finish(false, at: old)
        precondition(speaker.currentLine == 3 && speaker.speakingID == id)
        output.finish(true)
        precondition(results.last == true && speaker.speakingID == nil)
    }
}
