import Foundation

@main
struct MacSetupTest {
  static let missing = #"""
    {"listener":{"running":false},"permissions":{"microphone":"not-determined","accessibility":"denied","transcription_model":false},
     "model":{"name":"Parakeet Unified English","installed":false}}
    """#
  static let ready = #"""
    {"listener":{"running":true},"permissions":{"microphone":"ready","accessibility":"ready","transcription_model":true},
     "model":{"name":"Parakeet Unified English","installed":true}}
    """#

  static func main() throws {
    // A successful Google callback precedes the local settings restore.
    // Do not present the old choices as the result during this interval.
    precondition(!MacSetup.visible(linked: false, conflicts: [], syncing: false, lastSync: nil))
    precondition(!MacSetup.visible(linked: true, conflicts: [], syncing: true, lastSync: nil))
    precondition(MacSetup.visible(linked: true, conflicts: [], syncing: false, lastSync: Date()))
    precondition(MacSetup.visible(linked: true, conflicts: [], syncing: true, lastSync: Date()))
    precondition(
      !MacSetup.visible(linked: true, conflicts: ["global"], syncing: false, lastSync: Date()))
    let setup = try MacSetup(status: Data(missing.utf8))
    precondition(setup.required.map(\.action) == [.microphone, .accessibility, .pane("models")])
    precondition(setup.required.allSatisfy { !$0.ready })
    precondition(setup.required.last?.detail.contains("Parakeet") == true)
    let restored = try MacSetup(status: Data(ready.utf8))
    precondition(restored.required.count == 3 && restored.required.allSatisfy(\.ready))
    precondition(restored.dictationSummary == "Dictation is ready")
    let stopped = ready.replacingOccurrences(of: #""running":true"#, with: #""running":false"#)
    let paused = try MacSetup(status: Data(stopped.utf8))
    precondition(paused.required.allSatisfy(\.ready))
    precondition(paused.dictationSummary.contains("Reopen Flow Voice"))
    precondition(setup.dictationSummary == "Dictation · 0 of 3 ready")
    precondition((try? MacSetup(status: Data("{}".utf8))) == nil)
    let fields = Data(
      #"""
      {"settings":[
        {"key":"labs.keep_recordings","value":false,"available":true,"writable":true},
        {"key":"labs.local_ocr","value":true,"available":true,"writable":true},
        {"key":"labs.meeting_radar","value":false,"available":false,"writable":false},
        {"key":"meetings.enabled","value":true,"available":true,"writable":true},
        {"key":"meetings.calendar.connected","value":false,"available":true,"writable":false}]}
      """#.utf8)
    let review = try MacSetup(
      status: Data(ready.utf8), settings: fields,
      attention: ["labs.keep_recordings", "labs.meeting_radar", "bad"],
      screenAccess: false, cli: .signedOut)
    precondition(review.review.map(\.id).contains("screen"))
    precondition(
      review.review.first { $0.id == "labs.keep_recordings" }?.action
        == .pane("labs.keep_recordings"))
    precondition(!review.review.contains { $0.id == "bad" || $0.id == "labs.meeting_radar" })
    precondition(review.integrations.contains { $0.action == .signIn && !$0.ready })
    precondition(review.integrations.contains { $0.action == .pane("meetings") && !$0.ready })
    let alternate = try MacSetup(
      status: Data(ready.utf8), settings: fields, cli: .alternate("Kiro CLI", installed: true))
    precondition(alternate.integrations.first?.title == "AI provider · Kiro CLI")
    precondition(alternate.integrations.first?.ready == false)
    precondition(!alternate.integrations.contains { $0.action == .signIn || $0.action == .installCodex })
    let again = try MacSetup(
      status: Data(ready.utf8), settings: fields, screenAccess: true,
      cli: .signedIn, hasProject: true, controller: true)
    precondition(again.review.first { $0.id == "screen" }?.ready == true)
    precondition(again.integrations.first { $0.id == "ask" }?.ready == true)
    precondition(again.integrations.first { $0.id == "computer" }?.ready == true)
    print("Missing permissions and speech model lead to the right setup controls.")
  }
}
