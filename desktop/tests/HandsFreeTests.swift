import Foundation

// Exercise the same VoiceModel and JSONL helper as the app, without opening
// the room mic or sending text to a real account.
@MainActor
private final class TestMic: ConversationInput {
    var hasPendingSpeech = false
    var possibleSpeech = false
    private(set) var reply: ((ConversationMic.Event) -> Void)?
    var available = true
    var buffered: String?
    func start(device: String?, avoidBluetooth: Bool, receive: @escaping (ConversationMic.Event) -> Void) -> Bool {
        guard available else { return false }
        reply = receive
        return true
    }
    func stop() { reply = nil; buffered = nil; hasPendingSpeech = false }
    func limit(to seconds: Int?) {}
    func finish() { reply?(.quietTimeout) }
    func retry() {
        if let buffered {
            self.buffered = nil
            say(buffered)
        }
    }
    func say(_ text: String) {
        precondition(reply != nil)
        reply?(.speech)
        hasPendingSpeech = buffered != nil
        reply?(.finished(Data(text.utf8)))
    }
}

@MainActor
func runHandsFreeTests(_ executable: URL, root: URL, defaults: UserDefaults) async throws {
    let now = ContinuousClock.now
    var echo = PlaybackEcho()
    echo.spoken("the last question", now: now)
    let overlap = echo.takeOverlap(now: now + .milliseconds(100))
    precondition(PlaybackEcho.matches(["the", "last", "question"], overlap: overlap))
    precondition(!PlaybackEcho.matches(["question"], overlap: overlap))
    precondition(!PlaybackEcho.matches(["the", "last", "question", "again"], overlap: overlap))
    echo.spoken("the last question", now: now)
    precondition(echo.takeOverlap(now: now + .seconds(1)).isEmpty)
    precondition(VoiceReply.reviewDelay("If we change this and") > VoiceReply.reviewDelay("Ready."))

    let mic = TestMic()
    let output = FakeAskSpeechOutput()
    var active = true
    let chat = VoiceModel(executable: executable, defaults: defaults, speaker: AskSpeaker(output: output),
                          makeMic: { mic }, appIsActive: { active })
    defer { chat.shutdown() }
    chat.launch()
    chat.selectProject(root.appending(path: "hands-free"))
    try await VoiceModelTests.wait { chat.ready && !chat.providers.busy && chat.askProvider != nil }
    chat.startHandsFree()
    precondition(!chat.voiceChat && mic.reply == nil)
    chat.setHandsFreeLab(true)
    chat.draft = "typed"
    chat.startHandsFree()
    precondition(chat.handsFree && chat.idle && !chat.autoSendPending && mic.reply == nil)
    chat.endVoiceChat()
    chat.draft = ""
    chat.startVoiceChat()
    try await VoiceModelTests.wait { chat.idle && !chat.draft.isEmpty }
    precondition(!chat.handsFree && !chat.autoSendPending && chat.draft == "opening words")
    chat.endVoiceChat()
    chat.draft = ""

    func listen() {
        chat.startHandsFree()
        precondition(chat.handsFree && chat.phase == .starting)
        mic.reply?(.ready)
        precondition(chat.monitoring && chat.phase == .recording)
    }
    listen()
    mic.say("...")
    try await VoiceModelTests.wait { chat.phase == .recording }
    mic.say("Continue")
    try await VoiceModelTests.wait { chat.phase == .recording }
    precondition(chat.draft.isEmpty)
    mic.say("Keep this")
    try await VoiceModelTests.wait { chat.autoSendPending }
    chat.cancelAutoSend()
    precondition(!chat.handsFree && !chat.monitoring && chat.draft == "Keep this")
    chat.draft = ""
    listen()
    mic.say("Never send")
    try await VoiceModelTests.wait { chat.autoSendPending }
    active = false
    chat.resignActive()
    active = true
    precondition(chat.draft == "Never send" && !chat.autoSendPending && !chat.voiceChat)
    chat.draft = ""
    listen()
    mic.say("No delivery")
    try await VoiceModelTests.wait { chat.autoSendPending }
    chat.setHandsFreeLab(false)
    precondition(!chat.voiceChat && !chat.autoSendPending && chat.turns.isEmpty)
    chat.setHandsFreeLab(true)
    chat.draft = ""
    listen()
    mic.say("Do not submit")
    try await VoiceModelTests.wait { chat.autoSendPending }
    chat.draft = "typed correction"
    try await Task.sleep(for: .milliseconds(1400))
    precondition(!chat.voiceChat && !chat.autoSendPending && chat.turns.isEmpty && chat.draft == "typed correction")
    chat.draft = ""
    listen()
    mic.say("Incomplete")
    try await VoiceModelTests.wait { chat.autoSendPending }
    mic.possibleSpeech = true
    try await VoiceModelTests.wait { !chat.voiceChat }
    precondition(chat.turns.isEmpty && chat.draft == "Incomplete")
    mic.possibleSpeech = false
    chat.draft = ""

    for id in ["codex", "kiro-cli", "claude", "agy", "opencode", "kimi"] {
        chat.openChat(nil)
        chat.providers.select(chat.providers.catalog!.choices.first { $0.id == id }!)
        try await VoiceModelTests.wait { !chat.providers.busy && chat.askProvider?.id == id }
        if id != "codex" {
            chat.startHandsFree()
            precondition(!chat.voiceChat)
            chat.setSaveLocally(true)
        }
        listen()
        mic.buffered = id
        mic.say("Question for")
        try await VoiceModelTests.wait { chat.autoSendPending }
        precondition(chat.draft == "Question for " + id)
        try await VoiceModelTests.wait { chat.phase == .starting && chat.turns.count == 1 }
        precondition(chat.speakingID == nil)
        let name = chat.conversation
        mic.reply?(.ready)
        precondition(chat.speakingID != nil && chat.monitoring && name != nil)
        if id == "codex" {
            chat.toggleReading()
            let spoken = output.utterances.count
            chat.repeatSentence()
            precondition(chat.phase == .starting && output.utterances.count == spoken)
            mic.reply?(.ready)
            precondition(chat.monitoring && output.utterances.count == spoken + 1)
            output.word("Answer for codex")
            mic.say("Answer for Codex")
            precondition(chat.paused)
            try await VoiceModelTests.wait { !chat.paused && chat.idle }
            mic.say("mm hmm")
            try await VoiceModelTests.wait { !chat.paused && chat.idle }
            mic.buffered = "..."
            mic.say("...")
            try await VoiceModelTests.wait { !chat.paused && chat.idle }
            mic.say("Pause reading")
            try await VoiceModelTests.wait { chat.paused && chat.idle }
            mic.say("Continue.")
            try await VoiceModelTests.wait { !chat.paused && chat.idle }
            precondition(chat.draft.isEmpty && chat.turns.count == 1)
        }
        if id == "kimi" {
            output.finish(true)
            precondition(chat.phase == .recording && chat.monitoring)
        }
        mic.say("Why")
        precondition(id == "kimi" || chat.paused)
        try await VoiceModelTests.wait { chat.autoSendPending }
        mic.say("this approach?")
        try await VoiceModelTests.wait { chat.autoSendPending }
        precondition(chat.draft == "Why this approach?")
        try await VoiceModelTests.wait { chat.phase == .starting && chat.turns.count == 2 }
        precondition(chat.turns.last?.question == "Why this approach?" && chat.conversation == name)
        mic.reply?(.ready)
        precondition(chat.monitoring)
        if id == "codex" {
            output.finish(true)
            mic.say("Continue")
            try await VoiceModelTests.wait { chat.phase == .starting }
            mic.reply?(.ready)
            precondition(chat.speakingID == chat.turns.first?.id)
            output.finish(true)
            precondition(chat.monitoring && chat.phase == .recording)
        }
        mic.say("Stop reading.")
        try await VoiceModelTests.wait { !chat.voiceChat }
        precondition(chat.idle && !chat.handsFree && !chat.monitoring && chat.draft.isEmpty)
    }
    chat.draft = "slow"
    chat.startHandsFree()
    chat.submit()
    precondition(chat.phase == .asking && !chat.monitoring)
    chat.endVoiceChat()
    precondition(chat.phase == .asking)
    try await VoiceModelTests.wait { chat.idle }
    precondition(chat.turns.last?.question == "slow" && !chat.handsFree && chat.speakingID == nil)
    mic.available = false
    chat.startHandsFree()
    precondition(!chat.handsFree && !chat.monitoring && chat.idle && !chat.error.isEmpty)
    mic.available = true
    chat.selectProject(root)
    try await VoiceModelTests.wait { chat.ready && !chat.loading }
    chat.openChat("review")
    try await VoiceModelTests.wait { chat.idle && chat.turns.count == 2 }
    chat.setGrillLab(true)
    chat.toggleGrill()
    chat.startHandsFree()
    mic.reply?(.ready)
    mic.say("Pause reading")
    try await VoiceModelTests.wait { !chat.voiceChat }
    precondition(chat.draft.isEmpty)
    chat.draft = "Plan access"
    chat.startHandsFree()
    chat.read(chat.turns.last!)
    chat.toggleReading()
    chat.toggleReading()
    chat.repeatSentence()
    precondition(!chat.monitoring && !chat.paused && mic.reply == nil && chat.draft == "Plan access")
    chat.submit()
    try await VoiceModelTests.wait { chat.phase == .starting }
    mic.reply?(.ready)
    output.finish(true)
    mic.say("recorded words")
    try await VoiceModelTests.wait { chat.phase == .starting && chat.turns.count == 4 }
    precondition(chat.grillDecisions.first?.answer == "recorded words")
    chat.endVoiceChat()
    print("Hands-free interruptions, automatic follow-ups, cancellation and context passed for six CLI fixtures.")
}
