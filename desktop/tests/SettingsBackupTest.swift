import Foundation

@main
struct SettingsBackupTest {
  static func main() async throws {
    let source = Data(
      #"{"status":"done","settings":[{"key":"sound_effects","value":true,"writable":true,"available":true},{"key":"labs.dictation_style_choice","value":"casual","writable":true,"available":true},{"key":"labs.keep_recordings","value":true,"writable":true,"available":true},{"key":"labs.modes_editor","value":true,"writable":false,"available":true},{"key":"dictation_processing.modes","value":[{"command":"hidden"}],"writable":true,"available":true}]}"#
        .utf8)
    let local = try VoicePreferences.settings(source)
    let bytes = try local.encoded()
    let restored = try VoicePreferences.decode(bytes)
    precondition(restored == local && restored.values.count == 2)
    precondition(!String(decoding: bytes, as: UTF8.self).contains("hidden"))
    for payload in [
      #"{"version":1,"values":{"labs.keep_recordings":true}}"#,
      #"{"version":1,"values":{"sound_effects":"true"}}"#,
      #"{"version":1,"values":{"sound_effects":1}}"#,
      #"{"version":2,"values":{"sound_effects":true}}"#,
      #"{"version":1,"values":{"labs.dictation_style_choice":"command"}}"#,
    ] {
      precondition((try? VoicePreferences.decode(Data(payload.utf8))) == nil)
    }
    let changes = restored.changes(from: VoicePreferences(values: ["sound_effects": .flag(false)]))
    precondition(changes == ["sound_effects": .flag(true)])
    let reply = "GET /?state=test&code=example HTTP/1.1\r\nHost: 127.0.0.1:44881\r\n\r\n"
    precondition(GoogleSignIn.code(reply, port: 44881, state: "test") == "example")
    precondition(GoogleSignIn.code(reply, port: 44881, state: "wrong") == nil)
    precondition(GoogleSignIn.code(reply, port: 44882, state: "test") == nil)
    var uploaded = false
    let drive = SettingsDrive(token: "fixture") { request in
      precondition(request.url?.host == "www.googleapis.com")
      precondition(request.value(forHTTPHeaderField: "Authorization") == "Bearer fixture")
      if request.httpMethod == "POST" {
        let data = request.httpBody!
        precondition(data.range(of: bytes) != nil)
        precondition(String(decoding: data, as: UTF8.self).contains("appDataFolder"))
        uploaded = true
        return Data("{}".utf8)
      }
      if request.url!.path.hasSuffix("/fixture-id") { return bytes }
      precondition(request.url!.query!.contains("appDataFolder"))
      return Data(
        (uploaded ? #"{"files":[{"id":"fixture-id","version":"1"}]}"# : #"{"files":[]}"#).utf8)
    }
    try await drive.backup(local, replacing: nil)
    let snapshot = try await drive.fetch()
    precondition(snapshot?.settings == local)
    do {
      try await drive.backup(local, replacing: nil)
      fatalError("A concurrent backup was overwritten")
    } catch let problem as TransferError {
      precondition(problem == .conflict)
    }
    print(
      "Preferences round trip, filtering, callback validation and Drive conflict handling passed.")
  }
}
