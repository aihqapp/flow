import Foundation

@main
struct SyncTest {
  static func header() throws {
    precondition(GoogleAccountBadge.signedOut == 0 && GoogleAccountBadge.reconnect == 2)
    precondition(GoogleAccountBadge.connected(nil) == 1)
    precondition(GoogleAccountBadge.connected("") == 1)
    precondition(GoogleAccountBadge.connected(".private@example.test") == 1)
    precondition(Unicode.Scalar(GoogleAccountBadge.connected("sam@example.test")) == "S")
    precondition(Unicode.Scalar(GoogleAccountBadge.connected("7@example.test")) == "7")
    precondition(Unicode.Scalar(GoogleAccountBadge.connected("李@example.test")) == "李")

    let profile = try PortableProfile(
      data: Data(
        """
        {"settings":[
          {"key":"labs.appearance","value":true,"available":true,"writable":true},
          {"key":"labs.appearance_theme","value":"light","available":true,"writable":true,
           "choices":["system","light","dark"]}
        ]}
        """.utf8), prompts: [:])
    precondition(profile.values["labs.appearance"] == .flag(true))
    precondition(profile.values["labs.appearance_theme"] == .choice("light"))
    var dark = profile.values
    dark["labs.appearance_theme"] = .choice("dark")
    let changes = try profile.patch(dark)
    precondition(changes["labs.appearance_theme"] as? String == "dark")
  }

  static func usage(_ a: String, _ b: String) throws {
    let old = Data(#"{"format":2,"device":"\#(a)","edits":{}}"#.utf8)
    var replica = try JSONDecoder().decode(SyncReplica.self, from: old)
    try replica.validate()
    precondition(replica.usage == nil)
    let totals = UsageTotals(words: 321, dictations: 1, audioMs: 2_000)
    let usage = UsageReplica(
      total: totals, day: 20_100, today: totals,
      accuracy: AccuracyResult(percent: 86, measuredAt: 1_733_000_000_000))
    replica.usage = usage
    let data = try JSONEncoder().encode(replica)
    let decoded = try JSONDecoder().decode(SyncReplica.self, from: data)
    try decoded.validate()
    precondition(decoded == replica)
    let fields = try JSONSerialization.jsonObject(with: data) as? [String: Any]
    guard let metrics = fields?["usage"] as? [String: Any],
      Set(metrics.keys) == ["source", "total", "today", "day", "accuracy"],
      let counts = metrics["total"] as? [String: Any],
      Set(counts.keys) == ["words", "dictations", "audioMs"],
      let score = metrics["accuracy"] as? [String: Any],
      Set(score.keys) == ["percent", "measuredAt"]
    else { throw TransferError.invalid }

    // A settings change keeps this Mac's contribution, never another Mac's.
    for device in [a, b] {
      let plan = try SyncPlan.build(
        device: device, local: ["sound_effects": .flag(true)], base: [:], replicas: [replica])
      precondition(plan.outgoing.usage == (device == a ? usage : nil))
      precondition(plan.values == ["sound_effects": .flag(true)])
    }
    for invalid in [
      UsageReplica(source: "bad-source"), UsageReplica(day: -1),
      UsageReplica(today: totals), UsageReplica(total: UsageTotals(words: .max)),
      UsageReplica(accuracy: AccuracyResult(percent: 101, measuredAt: 1)),
      UsageReplica(accuracy: AccuracyResult(percent: 99, measuredAt: 0)),
    ] {
      replica.usage = invalid
      precondition((try? replica.validate()) == nil)
    }
  }

  static func newPrompts(_ a: String, _ b: String) throws {
    let key = "prompt/Review"
    let initial = try SyncPlan.build(
      device: a, local: ["sound_effects": .flag(true)], base: [:], replicas: [])
    var local = initial.values
    local[key] = .choice("Local draft")
    var remote = initial.values
    remote[key] = .choice("Remote draft")
    let writer = try SyncPlan.build(
      device: a, local: remote, base: initial.baseline, replicas: [initial.outgoing])
    let first = try SyncPlan.build(
      device: b, local: local, base: [:], replicas: [writer.outgoing])
    precondition(first.values == remote && first.conflicts.isEmpty && !first.publish)
    let concurrent = try SyncPlan.build(
      device: b, local: local, base: initial.baseline, replicas: [writer.outgoing])
    guard concurrent.conflicts == [key], !concurrent.publish else { throw TransferError.conflict }
    let keep = try SyncPlan.build(
      device: b, local: local, base: initial.baseline, replicas: [writer.outgoing], resolve: .local)
    precondition(keep.values == local && keep.publish)
    let identical = try SyncPlan.build(
      device: b, local: remote, base: initial.baseline, replicas: [writer.outgoing])
    precondition(identical.values == remote && identical.conflicts.isEmpty && !identical.publish)
  }

  static func modePriority(_ a: String, _ b: String) throws {
    func profile(_ names: [String]) throws -> PortableProfile {
      let rows = names.map { ["name": $0, "applications": ["Shared"]] as [String: Any] }
      let field: [String: Any] = [
        "key": PortableProfile.modes, "available": true, "writable": true, "value": rows,
      ]
      return try PortableProfile(
        data: JSONSerialization.data(withJSONObject: ["settings": [field]]), prompts: [:])
    }
    let cloud = try profile(["Work", "Default"])
    let local = try profile(["Zulu", "Work", "Alpha"])
    let first = try SyncPlan.build(device: a, local: cloud.values, base: [:], replicas: [])
    let restored = try SyncPlan.build(
      device: b, local: local.values, base: [:], replicas: [first.outgoing])
    let order = ["Work", "Default", "Zulu", "Alpha"]
    let patch = try local.patch(restored.values)
    let modes = patch[PortableProfile.modes] as? [[String: Any]]
    guard modes?.compactMap({ $0["name"] as? String }) == order else { throw TransferError.settings }
    precondition(restored.values["modeOrder"] == .list(order))
    precondition(restored.baseline["modeOrder"]?.value == .list(order))
    let replicas = [first.outgoing, restored.outgoing]
    let stable = try SyncPlan.build(
      device: b, local: restored.values, base: restored.baseline, replicas: replicas)
    let back = try SyncPlan.build(
      device: a, local: cloud.values, base: first.baseline, replicas: replicas)
    for result in [stable, back] {
      precondition(result.values == restored.values && !result.publish && result.conflicts.isEmpty)
    }
  }

  static func main() async throws {
    try header()
    let a = UUID().uuidString
    let b = UUID().uuidString
    try newPrompts(a, b)
    try modePriority(a, b)
    try usage(a, b)
    let p = "prompt/Jira"
    let f = "labs.keyboard_shortcuts"
    let s = "labs.dictation_style_choice"
    let first = try SyncPlan.build(
      device: a, local: [p: .choice("Draft a ticket"), f: .flag(true), s: .choice("casual")],
      base: [:], replicas: [])
    let second = try SyncPlan.build(
      device: b, local: [f: .flag(false), s: .choice("polished")], base: [:],
      replicas: [first.outgoing])
    precondition(second.values == first.values && !second.publish)
    var updated = first.values
    updated[f] = .flag(false)
    let left = try SyncPlan.build(
      device: a, local: updated, base: first.baseline, replicas: [first.outgoing])
    var offline = second.values
    offline[p] = .choice("Summarize this")
    let right = try SyncPlan.build(
      device: b, local: offline, base: second.baseline, replicas: [first.outgoing])
    let both = try SyncPlan.build(
      device: a, local: updated, base: left.baseline, replicas: [right.outgoing, left.outgoing])
    precondition(
      both.values[p] == offline[p] && both.values[f] == updated[f] && both.conflicts.isEmpty)
    var conflict = updated
    conflict[p] = .choice("Different")
    let drift = try SyncPlan.build(
      device: a, local: conflict, base: left.baseline, replicas: [left.outgoing, right.outgoing])
    precondition(drift.conflicts == [p])
    let resolved = try SyncPlan.build(
      device: a, local: conflict, base: left.baseline, replicas: [left.outgoing, right.outgoing],
      resolve: .local)
    precondition(resolved.publish && resolved.values[p] == conflict[p])
    var deleted = resolved.values
    deleted[p] = nil
    let deletion = try SyncPlan.build(
      device: a, local: deleted, base: resolved.baseline,
      replicas: [resolved.outgoing, right.outgoing])
    let refreshed = try SyncPlan.build(
      device: b, local: offline, base: right.baseline,
      replicas: [deletion.outgoing, right.outgoing])
    precondition(refreshed.values[p] == nil && !refreshed.publish && refreshed.conflicts.isEmpty)
    // Both computers saved a change before receiving the other device's write.
    var competing = first.values
    competing[p] = .choice("Concurrent")
    let writer = try SyncPlan.build(
      device: a, local: competing, base: first.baseline, replicas: [first.outgoing])
    var removing = second.values
    removing[p] = nil
    let remover = try SyncPlan.build(
      device: b, local: removing, base: second.baseline, replicas: [first.outgoing])
    let liveConflict = try SyncPlan.build(
      device: a, local: competing, base: writer.baseline,
      replicas: [writer.outgoing, remover.outgoing])
    precondition(liveConflict.conflicts == [p])
    let chooseDeletion = try SyncPlan.build(
      device: a, local: competing, base: writer.baseline,
      replicas: [writer.outgoing, remover.outgoing], resolve: .cloud)
    guard chooseDeletion.values[p] == nil else { throw TransferError.conflict }
    let invalid = SyncReplica(
      device: a, edits: ["labs.keep_recordings": .init(value: .flag(true), seen: [a: 1])])
    precondition((try? invalid.validate()) == nil)
    let client = GoogleSignIn.Client(client_id: "fixture", client_secret: nil)
    let authenticated = try await GoogleSignIn.signIn(
      client,
      open: { url in
        let items = URLComponents(url: url, resolvingAgainstBaseURL: false)!.queryItems!
        func parameter(_ name: String) -> String { items.first { $0.name == name }!.value! }
        precondition(url.host == "accounts.google.com" && parameter("access_type") == "offline")
        precondition(
          parameter("code_challenge_method") == "S256" && parameter("code_challenge").count == 43)
        precondition(parameter("scope") == "https://www.googleapis.com/auth/drive.appdata")
        let callback = URL(
          string: parameter("redirect_uri") + "?code=example&state=" + parameter("state"))!
        precondition(callback.host == "127.0.0.1")
        URLSession.shared.dataTask(with: callback) { _, _, _ in }.resume()
        return true
      },
      send: { request in
        let payload = String(decoding: request.httpBody!, as: UTF8.self)
        precondition(payload.contains("code_verifier=") && payload.contains("code=example"))
        return Data(
          #"{"token_type":"Bearer","expires_in":3600,"access_token":"a","refresh_token":"r","scope":"https://www.googleapis.com/auth/drive.appdata"}"#
            .utf8)
      })
    precondition(authenticated.refresh == "r")
    print("Browser callback on loopback, token exchange and offline grant passed with fixtures.")
    let renewed = try await GoogleSignIn.exchange(
      client, fields: ["refresh_token": "test", "grant_type": "refresh_token"]
    ) { request in
      precondition(request.url?.absoluteString == "https://oauth2.googleapis.com/token")
      precondition(
        request.httpMethod == "POST"
          && String(decoding: request.httpBody!, as: UTF8.self).contains("grant_type=refresh_token")
      )
      return Data(#"{"token_type":"Bearer","expires_in":3600,"access_token":"access"}"#.utf8)
    }
    precondition(renewed.refresh == "test" && renewed.drive.token == "access")
    let wrongScope = try? await GoogleSignIn.exchange(client, fields: ["code": "test"]) { _ in
      Data(
        #"{"token_type":"Bearer","expires_in":3600,"access_token":"access","refresh_token":"test","scope":"unexpected"}"#
          .utf8)
    }
    precondition(wrongScope == nil)
    let sidebar = try PortableProfile(
      data: Data(
        """
        {"settings":[
          {"key":"labs.compact_sidebar","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.continuous_dictation","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.dictation_recovery","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.flow_cli_routes","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.grill_me","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.hands_free_conversation","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.voice_accuracy","kind":"bool","value":true,"available":true,"writable":true},
          {"key":"labs.new_settings_window","kind":"bool","value":false,"available":true,"writable":true}
        ]}
        """.utf8), prompts: [:])
    precondition(sidebar.values == ["labs.new_settings_window": .flag(false)])
    precondition(sidebar.localLabs.isEmpty)
    let fresh = try PortableProfile(
      data: Data(
        #"{"settings":[{"key":"ui_language","value":null,"available":true,"writable":true,"kind":"choice","choices":["en","fr"]}]}"#
          .utf8), prompts: [:])
    var localized = fresh.values
    localized["ui_language"] = .choice("fr")
    let converted = try fresh.patch(localized)
    guard fresh.values["ui_language"] == .unset, converted["ui_language"] as? String == "fr" else {
      throw TransferError.settings
    }
    let source = Data(
      #"{"settings":[{"key":"dictation_processing.modes","available":true,"writable":true,"value":[{"name":"Chat","applications":["ChatApp"],"flow_style":"casual","speech":{"model":"local-model"},"transformations":["lowercase","do-not-run"],"post_processing":{"enabled":true,"prompt":"Be succinct"}}]},{"key":"labs.local_ocr","available":true,"writable":true,"value":true},{"key":"labs.keep_recordings","available":true,"writable":true,"value":true},{"key":"microphone","available":true,"writable":true,"value":"private-device"}]}"#
        .utf8)
    let profile = try PortableProfile(data: source, prompts: ["My prompt": "Shorten"])
    let data = try JSONEncoder().encode(profile.values)
    let json = String(decoding: data, as: UTF8.self)
    precondition(
      json.contains("casual") && json.contains("Shorten") && json.contains("Be succinct"))
    precondition(
      !json.contains("do-not-run") && !json.contains("local-model")
        && !json.contains("private-device"))
    precondition(
      profile.values["labs.keep_recordings"] == nil && profile.values["labs.local_ocr"] == nil)
    print(
      "Automatic bootstrap, offline merge, simultaneous edits, conflict resolution, deletions and mode filtering passed."
    )
  }
}
