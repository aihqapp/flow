import Foundation

// Only interpret a card on a reviewed interview turn. A CLI can answer in
// ordinary prose. Never use reply content as a command or a mode.
struct GrillCard {
    let question: String
    let recommendation: String
    let choices: [String]
    let why: String

    private struct Response: Decodable {
        let question: String
        let recommendation: String
        var choices: [String]?
        var why: String?
    }

    static func parse(_ source: String) -> GrillCard? {
        guard source.utf8.count <= 64 * 1024 else { return nil }
        var json = source.trimmingCharacters(in: .whitespacesAndNewlines)
        if json.hasPrefix("```"), json.hasSuffix("```"), let line = json.firstIndex(of: "\n"),
           ["```json", "```"].contains(json[..<line].lowercased()) {
            json = String(json[line...].dropLast(3))
        }
        func valid(_ text: String) -> Bool {
            !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
            !text.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
        }
        guard let raw = try? JSONDecoder().decode(Response.self, from: Data(json.utf8)),
              raw.question.utf8.count <= 16 * 1024, valid(raw.question), valid(raw.recommendation) else { return nil }
        let choices = raw.choices ?? []
        let usable = (2...3).contains(choices.count) && Set(choices).count == choices.count && choices.allSatisfy(valid)
        return Self(question: raw.question, recommendation: raw.recommendation,
                    choices: usable ? choices : [], why: raw.why.flatMap { valid($0) ? $0 : nil } ?? "")
    }

    static func looksStructured(_ source: String) -> Bool {
        let value = source.drop(while: \.isWhitespace)
        return value.hasPrefix("{") || value.hasPrefix("```json") || value.hasPrefix("```\n{")
    }

    var spoken: String { question + "\n\n" + recommendation }
    var markdown: String {
        [spoken, choices.map { "- " + $0 }.joined(separator: "\n"), why]
            .filter { !$0.isEmpty }.joined(separator: "\n\n")
    }
}

struct GrillDecision {
    let question: String
    let answer: String
    let card: GrillCard?
}

// Replay accepted exchanges in this chat. Revisiting a decision changes
// the active branch while every original turn remains in history.
struct GrillInterview {
    enum Edit: Equatable { case revise(Int), wrap }
    var active = false
    var clarifying = false
    var edit: Edit?
    private(set) var decisions = [GrillDecision]()
    private var last: Turn?

    var started: Bool { last != nil }
    var promptID: UUID? { last?.id }
    var revision: Int? {
        if case let .revise(index) = edit { return index }
        return nil
    }
    var prompt: GrillCard? {
        if let revision { return decisions[revision].card }
        return last?.grillCard
    }
    private var prepared: (text: String, step: GrillStep)? {
        switch edit {
        case let .revise(index):
            let decision = decisions[index]
            return (decision.answer, GrillStep(action: .revise, question: decision.question, index: index))
        case .wrap: return ("Wrap up", GrillStep(action: .wrap))
        case nil: return nil
        }
    }

    var preparedText: String? { prepared?.text }
    var next: GrillStep? {
        guard active else { return nil }
        if let prepared { return prepared.step }
        guard let last, !last.isGrillPlan else { return GrillStep(action: .start) }
        let question = last.grillCard?.question ?? String(decoding: last.answer.utf8.prefix(4096), as: UTF8.self)
        return GrillStep(action: clarifying ? .clarify : .reply, question: question)
    }

    // Only keep the intention of an unsent draft. Rebuild the actual
    // questions and answers from the verified transcript on every reopen.
    mutating func restoreDraft(_ step: GrillStep?) {
        active = step != nil
        clarifying = step?.action == .clarify && step?.question == next?.question
        if step?.action == .wrap && started { edit = .wrap }
        if step?.action == .revise, let index = step?.index, decisions.indices.contains(index),
           decisions[index].question == step?.question {
            edit = .revise(index)
        }
    }

    mutating func accept(_ turn: Turn) {
        guard let step = turn.grill else {
            // A regular question pauses the interview in this chat. Only a
            // new interview should replace the decisions when replaying it.
            active = false
            clarifying = false
            edit = nil
            return
        }
        switch step.action {
        case .start: decisions.removeAll()
        case .reply, .revise:
            guard let question = step.question else { self = GrillInterview(); return }
            var card = last?.grillCard
            if step.action == .revise {
                guard let index = step.index, decisions.indices.contains(index),
                      decisions[index].question == question else { self = GrillInterview(); return }
                card = decisions[index].card
                decisions.removeSubrange(index...)
            }
            decisions.append(GrillDecision(question: question, answer: turn.question, card: card))
        case .wrap, .clarify: break
        }
        edit = nil
        clarifying = false
        active = !turn.isGrillPlan
        // A prose clarification leaves the existing question and choices open.
        if step.action != .clarify || turn.grillCard != nil { last = turn }
    }
}
