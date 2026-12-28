import Foundation

func runClarifyTests() {
    var interview = GrillInterview()
    let first = Turn(question: "Idea", answer: #"{"question":"Who?","recommendation":"The team.","choices":["A","B"]}"#,
                     provider: "CLI", grill: GrillStep(action: .start))
    interview.accept(first)
    interview.clarifying = true
    let clarification = interview.next
    precondition(clarification == GrillStep(action: .clarify, question: "Who?"))
    var reopened = GrillInterview()
    reopened.accept(first)
    reopened.restoreDraft(clarification)
    precondition(reopened.clarifying && reopened.next == clarification)

    // An explanation in prose keeps the current question open.
    let prose = Turn(question: "Explain line 2", answer: "The team owns this.", provider: "CLI", grill: clarification)
    interview.accept(prose)
    precondition(interview.decisions.isEmpty && !interview.clarifying)
    precondition(interview.promptID == first.id && interview.next == GrillStep(action: .reply, question: "Who?"))

    // A corrected card still occupies the same place in the interview.
    interview.clarifying = true
    let card = Turn(question: "Clarify that", answer: #"{"question":"Which team?","recommendation":"Blue."}"#,
                    provider: "CLI", grill: interview.next)
    interview.accept(card)
    precondition(interview.decisions.isEmpty && interview.promptID == card.id)
    let reply = Turn(question: "Blue", answer: "When?", provider: "CLI", grill: interview.next)
    interview.accept(reply)
    precondition(interview.decisions.count == 1 && interview.decisions[0].question == "Which team?")

    var replay = GrillInterview()
    for turn in [first, prose, card, reply] { replay.accept(turn) }
    precondition(replay.next == interview.next && replay.decisions.count == 1)
    let aside = Turn(question: "Explain the project.", answer: "A demo.", provider: "CLI")
    replay.accept(aside)
    precondition(!replay.active && replay.next == nil)
    replay.active = true
    precondition(replay.next == interview.next && replay.decisions.first?.answer == "Blue")
    replay.edit = .revise(0)
    precondition(replay.next == GrillStep(action: .revise, question: "Which team?", index: 0))
    replay.edit = .wrap
    precondition(replay.next == GrillStep(action: .wrap))
    replay.accept(first)
    precondition(replay.decisions.isEmpty && replay.promptID == first.id)
}
