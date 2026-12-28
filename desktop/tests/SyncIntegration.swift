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
    let day: Int64 = 20_100
    try FlowMetrics.record(store: a, day: day, words: 321, audioMs: 2_000)
    try FlowMetrics.saveAccuracy(store: a, percent: 86)
    let sent = try await session.run(drive)
    precondition(sent.changed && sent.conflicts.isEmpty)
    let first = UsageTotals(words: 321, dictations: 1, audioMs: 2_000)
    precondition(sent.snapshot.first?.copy.usage?.total == first)
    let copy = try await other.run(drive)
    let restored = try FlowMetrics.summary(store: b, day: day, binding: "test-account")
    precondition(restored.total == first && restored.today == first)
    precondition(restored.accuracy?.percent == 86)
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
    try FlowMetrics.record(store: b, day: day, words: 23, audioMs: 3_000)
    mock.offline = true
    do {
      _ = try await restart.run(drive)
      fatalError("Expected offline")
    } catch is URLError {}
    mock.offline = false
    _ = try await restart.run(drive)
    let incoming = try await session.run(drive)
    precondition(incoming.profile.prompts == ["Jira": "Make a story", "Reply": "Reply briefly"])
    let expected = UsageTotals(words: 344, dictations: 2, audioMs: 5_000)
    let contributions = incoming.snapshot.compactMap { $0.copy.usage?.total.words }.sorted()
    precondition(contributions == [23, 321])
    let writes = mock.writes
    for store in [a, b] {
      let check = SettingsCoordinator(store: store, binding: "test-account")
      _ = try await check.run(drive)
      let summary = try FlowMetrics.summary(store: store, day: day, binding: "test-account")
      precondition(summary.total == expected && summary.today == expected)
      precondition(summary.accuracy?.percent == 86)
    }
    precondition(mock.writes == writes)
    // Even an accuracy-only change must publish without a settings edit.
    try FlowMetrics.saveAccuracy(store: b, percent: 93)
    let updated = try await restart.run(drive)
    precondition(updated.changed && mock.writes == writes + 1)
    _ = try await session.run(drive)
    let latest = try FlowMetrics.summary(store: a, day: day, binding: "test-account")
    precondition(latest.total == expected && latest.accuracy?.percent == 93)
    print("Home totals and accuracy restored. Offline contributions synced once across restarts.")
    // Both installations have the same older profile. Upload once per file,
    // then cold-start the coordinators and restore onto a fresh ledger.
    let prior = OldFlowTotals(words: 765, audioMs: 70_000)
    for store in [a, b] {
      _ = try FlowMetrics.reconcileOldFlow(store: store, binding: "test-account", copies: [prior])
    }
    _ = try await session.run(drive)
    _ = try await restart.run(drive)
    let published = mock.writes
    let combined = UsageTotals(words: 1_109, dictations: 2, audioMs: 75_000)
    for store in [a, b] {
      let check = SettingsCoordinator(store: store, binding: "test-account")
      let synced = try await check.run(drive)
      precondition(synced.snapshot.compactMap { $0.copy.oldFlowV1 } == [prior, prior])
      let summary = try FlowMetrics.summary(store: store, day: day, binding: "test-account")
      precondition(summary.total == combined && summary.today == expected)
      precondition(summary.accuracy?.percent == 93)
    }
    precondition(mock.writes == published)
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
    let fresh = SettingsStore(folder: URL(fileURLWithPath: args[4]), executable: binary)
    let recovery = SettingsCoordinator(store: fresh, binding: "test-account")
    _ = try await recovery.run(drive)
    _ = try await recovery.run(drive)
    let recovered = try FlowMetrics.summary(store: fresh, day: day, binding: "test-account")
    precondition(recovered.total == combined && recovered.today == expected)
    print("Old Flow restored once across repeated installs and sync. Today was unchanged.")
    print(
      "Relaunch, offline retry, reverse sync, concurrent edit review and cross-device deletion passed."
    )
  }
}
