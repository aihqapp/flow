import Foundation

// Exercise the production Drive request paths and JSON format offline. Only
// the transport is replaced. No client file, OAuth grant or network required.
final class FixtureDrive {
  var files: [String: (Int, Data)] = [:]
  var offline = false
  var writes = 0
  func send(_ request: URLRequest) async throws -> Data {
    if offline { throw URLError(.notConnectedToInternet) }
    guard let url = request.url, url.host == "www.googleapis.com",
      request.value(forHTTPHeaderField: "Authorization") == "Bearer fixture"
    else { throw TransferError.invalid }
    let id = url.lastPathComponent
    if request.httpMethod == "GET", id == "files" {
      let legacy = (url.query?.removingPercentEncoding ?? "").contains("preferences-v1")
      let entries: [[String: String]] =
        legacy ? [] : files.map { ["id": $0.key, "version": String($0.value.0)] }
      return try JSONSerialization.data(withJSONObject: ["files": entries])
    }
    if request.httpMethod == "GET", let file = files[id] { return file.1 }
    guard let body = request.httpBody else { throw TransferError.invalid }
    if request.httpMethod == "POST" {
      let parts = String(decoding: body, as: UTF8.self).components(separatedBy: "\r\n\r\n")
      guard parts.count == 3, parts[1].contains("appDataFolder"),
        parts[1].contains("flow-voice-sync-v2.json")
      else { throw TransferError.invalid }
      files[UUID().uuidString] = (1, Data(parts[2].components(separatedBy: "\r\n")[0].utf8))
    } else if request.httpMethod == "PATCH", let old = files[id] {
      files[id] = (old.0 + 1, body)
    } else {
      throw TransferError.invalid
    }
    writes += 1
    return Data("{}".utf8)
  }
}

@main struct SyncIntegration {
  @MainActor static func main() async throws {
    let args = CommandLine.arguments
    let binary = URL(fileURLWithPath: args[1])
    let a = SettingsStore(folder: URL(fileURLWithPath: args[2]), executable: binary)
    let b = SettingsStore(folder: URL(fileURLWithPath: args[3]), executable: binary)
    let mock = FixtureDrive()
    let drive = SettingsDrive(token: "fixture", send: mock.send)
    let session = SettingsCoordinator(store: a, binding: "test-account")
    let other = SettingsCoordinator(store: b, binding: "test-account")
    let sent = try await session.run(drive)
    precondition(sent.changed && sent.conflicts.isEmpty)
    let copy = try await other.run(drive)
    precondition(copy.profile.values["ui_language"] == .choice("en"))
    precondition(copy.profile.values["prompt/Jira"] == .choice("Build an issue"))
    precondition(copy.profile.values["labs.dictation_style_choice"] == .choice("notes"))
    precondition(copy.profile.values["labs.keyboard_shortcuts"] == .flag(true))
    precondition(copy.profile.values["labs.faster_live_text"] == .flag(true))
    precondition(copy.profile.values["mode/Chat"] == sent.profile.values["mode/Chat"])
    precondition(!copy.profile.localLabs.contains("labs.keep_recordings"))
    let stable = try await other.run(drive)
    precondition(!stable.changed)
    print(
      "Second running desktop restored Labs, style, app mode and named prompt. Audio opt-out retained."
    )
    let restart = SettingsCoordinator(store: b, binding: "test-account")
    try b.write(
      JSONEncoder().encode(["Jira": "Make a story", "Reply": "Reply briefly"]), to: b.prompts)
    mock.offline = true
    do {
      _ = try await restart.run(drive)
      fatalError("Expected offline")
    } catch is URLError {}
    mock.offline = false
    _ = try await restart.run(drive)
    let incoming = try await session.run(drive)
    precondition(incoming.profile.prompts == ["Jira": "Make a story", "Reply": "Reply briefly"])
    try a.write(JSONEncoder().encode(["Jira": "Mine"]), to: a.prompts)
    try b.write(JSONEncoder().encode(["Jira": "Theirs", "Reply": "Reply briefly"]), to: b.prompts)
    _ = try await restart.run(drive)
    let before = mock.writes
    let conflict = try await session.run(drive)
    precondition(conflict.conflicts == ["prompt/Jira"] && before == mock.writes)
    _ = try await session.run(drive, resolve: .local)
    let result = try await restart.run(drive)
    precondition(result.profile.prompts == ["Jira": "Mine"])
    precondition(mock.files.count == 2)
    print(
      "Relaunch, offline retry, reverse sync, concurrent edit review and cross-device deletion passed."
    )
  }
}
