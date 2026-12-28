import Foundation

func runVoiceReplyTests() {
    precondition(VoiceReply.parse("Pause.") == .pause)
    precondition(VoiceReply.parse("Continue where you left off.") == .resume)
    precondition(VoiceReply.parse("Stop!") == .stop)
    precondition(VoiceReply.parse("Stop reading, please.") == .stop)
    precondition(VoiceReply.parse("Please repeat the last sentence.") == .repeatSentence)
    precondition(VoiceReply.parse("Read from line three.") == .draft)
    precondition(VoiceReply.parse("Correct lines 1–3.") == .draft)
    precondition(VoiceReply.parse("Explain that last part.") == .draft)
    precondition(VoiceReply.parse("Continue working on this feature.") == .draft)
    precondition(VoiceReply.parse("Stop the server.") == .draft)

    // Decisions are supplied by the native detector. Loud noise cannot
    // start a turn, and a quiet voice must retain its opening sound.
    var audio = InterruptionAudio()
    let quiet = [Float](repeating: 0, count: 512)
    let loud = [Float](repeating: 0.09, count: 512)
    let soft = [Float](repeating: 0.001, count: 512)
    for _ in 0..<35 { precondition(!audio.append(loud, rate: 16000, speech: false)) }
    precondition(!audio.triggered && audio.samples.count == 8000 && audio.takePCM() == nil)
    for _ in 0..<3 { _ = audio.append(loud, rate: 16000, speech: true) }
    precondition(audio.possibleSpeech && !audio.triggered)
    _ = audio.append(quiet, rate: 16000, speech: false)
    precondition(!audio.triggered && !audio.possibleSpeech)
    for _ in 0..<4 { precondition(!audio.append(soft, rate: 16000, speech: true)) }
    precondition(audio.triggered && audio.samples.suffix(2048).allSatisfy { $0 == soft[0] })
    for _ in 0..<19 { precondition(!audio.append(quiet, rate: 16000, speech: false)) }
    precondition(audio.append(quiet, rate: 16000, speech: false))
    precondition(audio.takePCM()?.count == (8000 + 20 * 512) * 2)

    // Speech starts during the first recognition request. Keep capturing
    // with the same buffer and do not mistake the overlap for a new turn.
    precondition(!audio.triggered && audio.samples.count == 1600 && audio.takePCM() == nil)
    for _ in 0..<34 { precondition(!audio.append(soft, rate: 16000, speech: true)) }
    precondition(audio.triggered && audio.samples[1600] == soft[0])
    for _ in 0..<25 { precondition(!audio.append(quiet, rate: 16000, speech: false)) }
    _ = audio.append(soft, rate: 16000, speech: true)
    for _ in 0..<29 { precondition(!audio.append(quiet, rate: 16000, speech: false)) }
    precondition(audio.append(quiet, rate: 16000, speech: false))
    precondition(audio.takePCM()?.count == (1600 + 90 * 512) * 2)

    // A 48 kHz mic can produce uneven native blocks per detector frame.
    var device = InterruptionAudio()
    for size in [2048, 1024, 2048, 1024, 2048] {
        _ = device.append(Array(repeating: 0.01, count: size), rate: 48000, speech: true)
    }
    precondition(device.triggered && device.takePCM()?.count == (8192 / 3) * 2)
    print("Speech onset, turn pauses, continued input, local commands and ordinary drafts passed.")
}
