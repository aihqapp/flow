import Foundation

private final class PhotoFixture: URLProtocol {
  override class func canInit(with request: URLRequest) -> Bool { true }
  override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
  override func stopLoading() {}
  override func startLoading() {
    let url = request.url!
    precondition(url.host == "lh3.googleusercontent.com" && url.scheme == "https")
    precondition(request.value(forHTTPHeaderField: "Authorization") == nil)
    precondition(request.value(forHTTPHeaderField: "Cookie") == nil)
    precondition(!request.httpShouldHandleCookies && request.timeoutInterval == 5)
    let route = url.lastPathComponent
    var size = 1
    var status = 200
    var type = "image/png"
    switch route {
    case "png": size = 256 * 1024
    case "jpeg", "webp": type = "image/" + route
    case "empty": size = 0
    case "large": size = 256 * 1024 + 1
    case "html": type = "text/html"
    case "redirect": status = 302
    case "offline":
      client?.urlProtocol(self, didFailWithError: URLError(.notConnectedToInternet))
      return
    default: fatalError("Unexpected thumbnail request")
    }
    // Omit Content-Length to exercise the streaming cap.
    let response = HTTPURLResponse(
      url: url, statusCode: status, httpVersion: nil, headerFields: ["Content-Type": type])!
    client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
    client?.urlProtocol(self, didLoad: Data(repeating: 42, count: size))
    client?.urlProtocolDidFinishLoading(self)
  }
}

@main
struct SettingsBackupTest {
  static func profile() async throws {
    let base = "https://lh3.googleusercontent.com/"
    let drive = SettingsDrive(token: "fixture") { request in
      precondition(request.url?.path == "/drive/v3/about")
      precondition(request.value(forHTTPHeaderField: "Authorization") == "Bearer fixture")
      let query = URLComponents(url: request.url!, resolvingAgainstBaseURL: false)?.queryItems
      let fields = URLQueryItem(
        name: "fields", value: "user(permissionId,emailAddress,displayName,photoLink)")
      precondition(query == [fields])
      return Data(
        #"{"user":{"permissionId":"A","displayName":"Ada","photoLink":"\#(base)png"}}"#.utf8)
    }
    let account = try await drive.account()
    precondition(account.displayName == "Ada" && account.photoLink == base + "png")
    let malformed = SettingsDrive(token: "fixture") { _ in
      Data(#"{"user":{"permissionId":"A","photoLink":123,"displayName":false}}"#.utf8)
    }
    let fallback = try await malformed.account()
    precondition(fallback.permissionId == "A")
    precondition(fallback.photoLink == nil && fallback.displayName == nil)

    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [PhotoFixture.self]
    config.httpAdditionalHeaders = ["Authorization": "Bearer fixture", "Cookie": "test=true"]
    for link in [
      "", "http://lh3.googleusercontent.com/a", "https://googleusercontent.com/a",
      "https://other.example/a", "https://lh3.googleusercontent.com.other.example/a",
      "https://evil.example#@lh3.googleusercontent.com/a", "https://.googleusercontent.com/a",
      "https://user:pass@lh3.googleusercontent.com/a", "https://lh3.googleusercontent.com:443/a",
      "https://lh3.googleusercontent.com:badport/a", "https://lh3.googleusercontent.com:8443/a",
      base + "empty", base + "large", base + "html", base + "redirect", base + "offline",
    ] {
      let result = await GoogleProfilePhoto.fetch(link, configuration: config)
      precondition(result == nil)
    }
    for type in ["png", "jpeg", "webp"] {
      let result = await GoogleProfilePhoto.fetch(base + type, configuration: config)
      precondition(result?.count == (type == "png" ? 256 * 1024 : 1))
    }
  }

  static func main() async throws {
    try await profile()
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
      "Google profile photos, preferences, callback validation and Drive conflict handling passed.")
  }
}
