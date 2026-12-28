import Foundation

// Only whole playback commands run locally. Conversation mode decides when a reply is sent.
enum VoiceReply: Equatable {
    case pause, resume, stop, repeatSentence, draft

    static func parse(_ text: String) -> Self {
        var words = Self.words(text)
        if words.first == "please" { words.removeFirst() }
        if words.last == "please" { words.removeLast() }
        switch words.joined(separator: " ") {
        case "pause", "pause reading": return .pause
        case "continue", "resume", "keep reading", "continue reading", "resume reading",
             "continue where you left off", "continue from where you left off": return .resume
        case "stop", "stop reading", "stop speaking": return .stop
        case "repeat that", "repeat the last sentence", "repeat last sentence", "repeat this sentence": return .repeatSentence
        default: return .draft
        }
    }

    static func words(_ text: String) -> [String] {
        text.lowercased().split(whereSeparator: { !$0.isLetter && !$0.isNumber }).map(String.init)
    }

    // A brief acknowledgment during narration usually means "keep going".
    // After playback, the same utterance can be an interview answer.
    static func acknowledgment(_ words: [String]) -> Bool {
        ["mm", "hmm", "mm hmm", "mhm", "uh huh", "uhhuh", "aha"].contains(words.joined(separator: " "))
    }

    static func reviewDelay(_ text: String) -> Duration {
        let tail = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let trailing = ["and", "or", "because", "but", "so", "if", "when", "with", "then", "um", "uh"]
        if tail.hasSuffix(",") || tail.hasSuffix("…") || tail.hasSuffix("...") ||
            trailing.contains(words(tail).last ?? "") {
            return .seconds(2.5)
        }
        return .seconds(1.2)
    }
}

// Speech detection decides when to yield. Only guard against multi-word
// playback leaking straight back into the CLI. Sample overlap at speech
// onset so a slow transcription cannot affect the decision.
struct PlaybackEcho {
    private var recent = [String]()
    private var last: ContinuousClock.Instant?

    mutating func spoken(_ word: String, now: ContinuousClock.Instant = .now) {
        if let last, now - last > .seconds(1) { recent.removeAll() }
        recent.append(contentsOf: VoiceReply.words(word))
        recent = Array(recent.suffix(10))
        last = now
    }

    mutating func takeOverlap(now: ContinuousClock.Instant = .now) -> [String] {
        defer { self = PlaybackEcho() }
        guard let last, now - last < .milliseconds(600) else { return [] }
        return recent
    }

    static func matches(_ words: [String], overlap: [String]) -> Bool {
        guard words.count >= 3, words.count <= overlap.count else { return false }
        return overlap.suffix(words.count).elementsEqual(words) ||
            overlap.dropLast().suffix(words.count).elementsEqual(words)
    }
}
