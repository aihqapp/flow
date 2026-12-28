import AppKit
import CryptoKit
import Foundation

// The fallback badge uses one scalar. Never copy email addresses or
// Drive account IDs into window state, accessibility labels or preferences.
enum GoogleAccountBadge {
  static let signedOut: UInt32 = 0
  static let linked: UInt32 = 1
  static let reconnect: UInt32 = 2

  static func connected(_ nameOrEmail: String?) -> UInt32 {
    guard let first = nameOrEmail?.first, first.isLetter || first.isNumber,
      let initial = first.uppercased().precomposedStringWithCanonicalMapping.unicodeScalars.first
    else { return linked }
    return initial.value
  }
}

enum TransferError: String, Error {
  case oldFlowConflict = "Old Flow totals differ across copies. Sync paused to avoid counting them twice."
  case wrongAccount = "Sign in with the linked Google account or sign out first."
  case config = "Choose a Google Desktop OAuth client JSON file on this Mac."
  case keychain = "Flow Voice couldn’t access its saved sign-in. Check Keychain or sign in again."
  case auth = "Sign-in didn’t finish. Check your Google client and browser, then retry."
  case drive = "Google Drive is unavailable. Check Drive API access or sign in again."
  case invalid = "These settings are unreadable or unsupported. Nothing was restored."
  case conflict = "Settings changed during sync. Refresh before trying again."
  case settings = "Flow Voice couldn’t apply these settings. Check that the listener is running."
}

struct VoicePreferences: Codable, Equatable {
  // Positive schema only. No paths, shortcuts, commands, recording choices or free text.
  static let flags: Set<String> = [
    "sound_effects", "double_tap_lock", "double_tap_only", "cjk_spacing",
    "clean_up_what_i_say", "labs.live_text", "labs.filler_words", "labs.smart_spacing",
    "labs.history_actions", "labs.history_stats", "labs.history_stats_strip",
    "labs.modes_editor", "labs.appearance", "labs.liquid_glass_hud",
    "labs.classic_indicator", "labs.indicator_follows_mouse", "labs.dictation_style",
  ]
  static let choices = [
    "labs.dictation_style_choice": ["polished", "casual", "notes", "verbatim"],
    "indicator_position": ["top", "bottom", "hidden"],
    "labs.appearance_theme": ["system", "light", "dark"],
  ]

  enum Value: Codable, Equatable {
    case flag(Bool)
    case choice(String)
    init(from decoder: Decoder) throws {
      let field = try decoder.singleValueContainer()
      if let flag = try? field.decode(Bool.self) {
        self = .flag(flag)
      } else {
        self = .choice(try field.decode(String.self))
      }
    }
    func encode(to encoder: Encoder) throws {
      var field = encoder.singleValueContainer()
      switch self {
      case .flag(let value): try field.encode(value)
      case .choice(let value): try field.encode(value)
      }
    }
    var label: String {
      switch self {
      case .flag(let value): return value ? "On" : "Off"
      case .choice(let value): return value.capitalized
      }
    }
    func valid(for key: String) -> Bool {
      switch self {
      case .flag: return flags.contains(key)
      case .choice(let text): return choices[key]?.contains(text) == true
      }
    }
  }

  private(set) var version = 1
  let values: [String: Value]
  init(values: [String: Value]) { self.values = values }
  static func settings(_ data: Data) throws -> Self {
    guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
      let fields = object["settings"] as? [[String: Any]]
    else { throw TransferError.settings }
    var safe: [String: Value] = [:]
    for field in fields {
      guard let key = field["key"] as? String, flags.contains(key) || choices[key] != nil,
        field["writable"] as? Bool == true, field["available"] as? Bool == true,
        let value = field["value"]
      else { continue }
      let bytes = try JSONSerialization.data(withJSONObject: value, options: .fragmentsAllowed)
      if let item = try? JSONDecoder().decode(Value.self, from: bytes), item.valid(for: key) {
        safe[key] = item
      }
    }
    guard !safe.isEmpty else { throw TransferError.settings }
    return Self(values: safe)
  }
  static func decode(_ data: Data) throws -> Self {
    guard data.count <= 16384, let value = try? JSONDecoder().decode(Self.self, from: data),
      value.version == 1, !value.values.isEmpty, value.values.allSatisfy({ $1.valid(for: $0) })
    else { throw TransferError.invalid }
    return value
  }
  func encoded() throws -> Data {
    let encoder = JSONEncoder()
    encoder.outputFormatting = .sortedKeys
    let bytes = try encoder.encode(self)
    _ = try Self.decode(bytes)
    return bytes
  }
  func changes(from local: Self) -> [String: Value] {
    values.filter { key, item in local.values[key] != nil && local.values[key] != item }
  }
}

// Keep short-lived access tokens in memory. Never forward credentials on redirects.
private final class GoogleSession: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse,
    newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }
  static func send(_ request: URLRequest) async throws -> Data {
    let session = URLSession(
      configuration: .ephemeral, delegate: GoogleSession(), delegateQueue: nil)
    defer { session.invalidateAndCancel() }
    let (stream, response) = try await session.bytes(for: request)
    guard let http = response as? HTTPURLResponse else { throw TransferError.drive }
    if http.statusCode == 401
      || (request.url?.host == "oauth2.googleapis.com" && http.statusCode == 400)
    {
      throw TransferError.auth
    }
    guard (200..<300).contains(http.statusCode) else { throw TransferError.drive }
    return try await read(stream, limit: 2 * 1024 * 1024)
  }

  static func read(_ stream: URLSession.AsyncBytes, limit: Int) async throws -> Data {
    var data = Data()
    for try await byte in stream {
      guard data.count < limit else { throw TransferError.invalid }
      data.append(byte)
    }
    return data
  }
}

enum GoogleProfilePhoto {
  static func fetch(_ link: String) async -> Data? {
    await fetch(link, configuration: .ephemeral)
  }

  static func fetch(_ link: String, configuration: URLSessionConfiguration) async -> Data? {
    // Require a literal HTTPS origin without credentials, port or escaped host.
    guard link.utf8.count <= 4096,
      let url = URL(string: link, encodingInvalidCharacters: false),
      let host = url.host()?.lowercased(), host.hasSuffix(".googleusercontent.com"),
      !host.hasPrefix("."), !host.contains(".."), !host.contains("%"),
      link.lowercased().hasPrefix("https://\(host)/")
    else { return nil }

    // Public thumbnails never receive the Drive token, stored credentials or cookies.
    configuration.httpAdditionalHeaders = nil
    configuration.urlCredentialStorage = nil
    configuration.httpCookieStorage = nil
    configuration.httpShouldSetCookies = false
    configuration.urlCache = nil
    configuration.timeoutIntervalForResource = 5
    let session = URLSession(
      configuration: configuration, delegate: GoogleSession(), delegateQueue: nil)
    defer { session.invalidateAndCancel() }
    var request = URLRequest(url: url, timeoutInterval: 5)
    request.httpShouldHandleCookies = false
    let limit = 256 * 1024
    guard let (stream, response) = try? await session.bytes(for: request),
      let http = response as? HTTPURLResponse, http.statusCode == 200,
      http.expectedContentLength <= limit,
      let type = http.mimeType, ["image/jpeg", "image/png", "image/webp"].contains(type),
      let data = try? await GoogleSession.read(stream, limit: limit), !data.isEmpty
    else { return nil }
    return data
  }
}

struct SettingsDrive {
  struct Entry: Codable, Equatable {
    let id: String
    let version: String
  }
  struct Snapshot {
    let entry: Entry
    let settings: VoicePreferences
  }
  private let name = "flow-voice-preferences-v1.json"
  let token: String
  var send: (URLRequest) async throws -> Data = GoogleSession.send

  private func request(_ path: String, _ query: [String: String] = [:]) throws -> URLRequest {
    var parts = URLComponents()
    parts.scheme = "https"
    parts.host = "www.googleapis.com"
    parts.path = path
    parts.queryItems = query.map { URLQueryItem(name: $0, value: $1) }
    guard let url = parts.url else { throw TransferError.drive }
    var result = URLRequest(url: url, timeoutInterval: 25)
    result.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
    return result
  }
  struct Account: Decodable {
    let permissionId: String
    let emailAddress: String?
    let displayName: String?
    let photoLink: String?

    private enum CodingKeys: CodingKey { case permissionId, emailAddress, displayName, photoLink }

    init(from decoder: Decoder) throws {
      let user = try decoder.container(keyedBy: CodingKeys.self)
      permissionId = try user.decode(String.self, forKey: .permissionId)
      // Optional profile fields must never block settings sync.
      emailAddress = try? user.decode(String.self, forKey: .emailAddress)
      displayName = try? user.decode(String.self, forKey: .displayName)
      photoLink = try? user.decode(String.self, forKey: .photoLink)
    }
  }
  func account() async throws -> Account {
    struct About: Decodable {
      let user: Account
    }
    let data = try await send(
      request("/drive/v3/about", ["fields": "user(permissionId,emailAddress,displayName,photoLink)"]))
    return try JSONDecoder().decode(About.self, from: data).user
  }
  private func current() async throws -> Entry? {
    struct Listing: Decodable {
      let files: [Entry]
      let nextPageToken: String?
      let incompleteSearch: Bool?
    }
    let data = try await send(
      request(
        "/drive/v3/files",
        [
          "spaces": "appDataFolder", "q": "trashed = false and name = '\(name)'",
          "fields": "incompleteSearch,nextPageToken,files(id,version)", "pageSize": "2",
        ]))
    let listing = try JSONDecoder().decode(Listing.self, from: data)
    guard listing.files.count <= 1, listing.nextPageToken == nil, listing.incompleteSearch != true
    else { throw TransferError.conflict }
    guard let item = listing.files.first else { return nil }
    guard !item.id.isEmpty,
      item.id.utf8.allSatisfy({
        (48...57).contains($0) || (65...90).contains($0)
          || (97...122).contains($0) || $0 == 45 || $0 == 95
      })
    else { throw TransferError.invalid }
    return item
  }
  func fetch() async throws -> Snapshot? {
    guard let entry = try await current() else { return nil }
    let data = try await send(request("/drive/v3/files/" + entry.id, ["alt": "media"]))
    return Snapshot(entry: entry, settings: try VoicePreferences.decode(data))
  }
  func backup(_ settings: VoicePreferences, replacing previous: Entry?) async throws {
    let bytes = try settings.encoded()
    guard try await current() == previous else { throw TransferError.conflict }
    try await put(name: name, bytes: bytes, previous: previous)
  }
  private func put(name: String, bytes: Data, previous: Entry?) async throws {
    var upload: URLRequest
    if let previous {
      upload = try request("/upload/drive/v3/files/" + previous.id, ["uploadType": "media"])
      upload.httpMethod = "PATCH"
      upload.httpBody = bytes
      upload.setValue("application/json", forHTTPHeaderField: "Content-Type")
    } else {
      upload = try request("/upload/drive/v3/files", ["uploadType": "multipart"])
      upload.httpMethod = "POST"
      let boundary = UUID().uuidString
      upload.setValue("multipart/related; boundary=\(boundary)", forHTTPHeaderField: "Content-Type")
      let part = "--\(boundary)\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n"
      var body = Data(part.utf8)
      body += try JSONSerialization.data(withJSONObject: [
        "name": name, "parents": ["appDataFolder"],
      ])
      body += Data(("\r\n" + part).utf8) + bytes + Data("\r\n--\(boundary)--\r\n".utf8)
      upload.httpBody = body
    }
    try Task.checkCancellation()
    _ = try await send(upload)
  }
}

enum GoogleSignIn {
  private static let scope = "https://www.googleapis.com/auth/drive.appdata"
  struct Client: Decodable {
    let client_id: String
    let client_secret: String?
  }
  static func client(_ data: Data) throws -> Client {
    struct Configuration: Decodable { let installed: Client }
    guard data.count <= 32768,
      let config = try? JSONDecoder().decode(Configuration.self, from: data),
      config.installed.client_id.hasSuffix(".apps.googleusercontent.com")
    else { throw TransferError.config }
    return config.installed
  }

  static func code(_ header: String, port: UInt16, state: String) -> String? {
    let lines = header.components(separatedBy: "\r\n")
    let words = lines[0].split(separator: " ")
    guard words.count == 3, words[0] == "GET", words[1].hasPrefix("/?"),
      lines.dropFirst().filter({ $0.lowercased().hasPrefix("host:") }).map({ $0.lowercased() }) == [
        "host: 127.0.0.1:\(port)"
      ],
      let items = URLComponents(string: String(words[1]))?.queryItems
    else { return nil }
    let codes = items.filter { $0.name == "code" }
    let states = items.filter { $0.name == "state" }
    guard states.count == 1, states[0].value == state, codes.count == 1,
      !items.contains(where: { $0.name == "error" }),
      let value = codes[0].value, !value.isEmpty
    else { return nil }
    return value
  }

  private static func urlSafe(_ data: Data) -> String {
    data.base64EncodedString().replacingOccurrences(of: "+", with: "-")
      .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
  }

  // This blocking loop runs on a detached task. Bind only to IPv4 loopback
  // and use a new ephemeral port, verifier and state for each interaction.
  private static func authorize(_ client: Client, _ verifier: String, open: (URL) -> Bool) throws
    -> (String, String)
  {
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    guard fd >= 0 else { throw TransferError.auth }
    defer { close(fd) }
    var address = sockaddr_in()
    address.sin_family = sa_family_t(AF_INET)
    address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    address.sin_addr.s_addr = inet_addr("127.0.0.1")
    var length = socklen_t(address.sin_len)
    let bound = withUnsafeMutablePointer(to: &address) { ptr in
      ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
        Darwin.bind(fd, $0, length) == 0 && listen(fd, 4) == 0 && getsockname(fd, $0, &length) == 0
      }
    }
    guard bound else { throw TransferError.auth }
    let port = UInt16(bigEndian: address.sin_port)
    let redirect = "http://127.0.0.1:\(port)/"
    let state = UUID().uuidString
    let challenge = urlSafe(Data(SHA256.hash(data: Data(verifier.utf8))))
    var parts = URLComponents(string: "https://accounts.google.com/o/oauth2/v2/auth")!
    parts.queryItems = [
      "client_id": client.client_id, "redirect_uri": redirect, "response_type": "code",
      "scope": scope, "access_type": "offline", "state": state, "prompt": "select_account consent",
      "code_challenge": challenge, "code_challenge_method": "S256",
    ].map { URLQueryItem(name: $0, value: $1) }
    try Task.checkCancellation()
    guard let url = parts.url, open(url)
    else { throw TransferError.auth }
    let deadline = ContinuousClock.now + .seconds(180)
    while ContinuousClock.now < deadline {
      try Task.checkCancellation()
      var descriptor = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
      if poll(&descriptor, 1, 180) <= 0 { continue }
      let peer = accept(fd, nil, nil)
      guard peer >= 0 else { continue }
      defer { close(peer) }
      var disabled: Int32 = 1
      setsockopt(peer, SOL_SOCKET, SO_NOSIGPIPE, &disabled, socklen_t(MemoryLayout<Int32>.size))
      var timeout = timeval(tv_sec: 1, tv_usec: 0)
      setsockopt(peer, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
      var buffer = [UInt8](repeating: 0, count: 2048)
      var header = ""
      let readLimit = ContinuousClock.now + .seconds(3)
      while !header.contains("\r\n\r\n") && header.utf8.count < 16384
        && ContinuousClock.now < readLimit
      {
        let count = recv(peer, &buffer, 2048, 0)
        guard count > 0 else { break }
        header += String(decoding: buffer.prefix(count), as: UTF8.self)
      }
      guard header.contains("\r\n\r\n"),
        let value = code(header, port: port, state: state)
      else { continue }
      let reply =
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nReturn to Flow Voice to finish signing in."
      reply.withCString { _ = Darwin.send(peer, $0, reply.utf8.count, 0) }
      return (value, redirect)
    }
    throw TransferError.auth
  }

  struct Session {
    let drive: SettingsDrive
    let refresh: String
    let expires: Date
  }

  static func signIn(
    _ client: Client,
    open: @escaping @Sendable (URL) -> Bool = { url in
      DispatchQueue.main.sync { NSWorkspace.shared.open(url) }
    }, send: (URLRequest) async throws -> Data = GoogleSession.send
  ) async throws -> Session {
    let verifier = urlSafe(Data((0..<48).map { _ in UInt8.random(in: 0...255) }))
    let listener = Task.detached { try authorize(client, verifier, open: open) }
    let (code, redirect) = try await withTaskCancellationHandler {
      try await listener.value
    } onCancel: {
      listener.cancel()
    }
    try Task.checkCancellation()
    return try await exchange(
      client,
      fields: [
        "code": code, "code_verifier": verifier, "redirect_uri": redirect,
        "grant_type": "authorization_code",
      ], send: send)
  }

  static func resume(_ client: Client, token: String) async throws -> Session {
    try await exchange(client, fields: ["refresh_token": token, "grant_type": "refresh_token"])
  }
  static func exchange(
    _ client: Client, fields initial: [String: String],
    send: (URLRequest) async throws -> Data = GoogleSession.send
  ) async throws -> Session {
    var fields = initial
    fields["client_id"] = client.client_id
    fields["client_secret"] = client.client_secret
    var body = URLComponents()
    body.queryItems = fields.map { URLQueryItem(name: $0, value: $1) }
    var request = URLRequest(
      url: URL(string: "https://oauth2.googleapis.com/token")!, timeoutInterval: 25)
    request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
    request.httpMethod = "POST"
    request.httpBody = body.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B").data(
      using: .utf8)
    struct Response: Decodable {
      let access_token: String
      let scope: String?
      let refresh_token: String?
      let expires_in: Int
      let token_type: String
    }
    let data = try await send(request)
    guard
      let token = try? JSONDecoder().decode(Response.self, from: data),
      token.token_type.lowercased() == "bearer", !token.access_token.isEmpty,
      (token.scope ?? (initial["refresh_token"] == nil ? "" : scope)) == scope,
      let refresh = token.refresh_token ?? initial["refresh_token"], !refresh.isEmpty,
      token.expires_in > 0
    else { throw TransferError.auth }
    return Session(
      drive: SettingsDrive(token: token.access_token), refresh: refresh,
      expires: Date().addingTimeInterval(Double(token.expires_in)))
  }
}

extension SettingsDrive {
  private static let recordName = "flow-voice-sync-v2.json"
  struct Record {
    let entry: Entry
    let copy: SyncReplica
  }
  // Older backups are read only when bootstrapping an empty sync space.
  func legacy() async throws -> Preferences? {
    guard let backup = try await fetch() else { return nil }
    return backup.settings.values.mapValues {
      switch $0 {
      case .flag(let b): return .flag(b)
      case .choice(let s): return .choice(s)
      }
    }
  }
  func records(cached: [Record] = []) async throws -> [Record] {
    struct Listing: Decodable {
      let files: [Entry]
      let nextPageToken: String?
      let incompleteSearch: Bool?
    }
    let data = try await send(
      request(
        "/drive/v3/files",
        [
          "spaces": "appDataFolder", "q": "trashed = false and name = '\(Self.recordName)'",
          "fields": "nextPageToken,incompleteSearch,files(id,version)", "pageSize": "100",
        ]))
    let listing = try JSONDecoder().decode(Listing.self, from: data)
    guard listing.nextPageToken == nil, listing.incompleteSearch != true, listing.files.count <= 64
    else { throw TransferError.invalid }
    var result: [Record] = []
    for item in listing.files {
      guard item.id.range(of: "^[A-Za-z0-9_-]{1,512}$", options: .regularExpression) != nil else {
        throw TransferError.invalid
      }
      if let existing = cached.first(where: { $0.entry == item }) {
        result.append(existing)
        continue
      }
      let bytes = try await send(request("/drive/v3/files/" + item.id, ["alt": "media"]))
      let copy = try JSONDecoder().decode(SyncReplica.self, from: bytes)
      try copy.validate()
      result.append(Record(entry: item, copy: copy))
    }
    return result
  }
  func publish(_ replica: SyncReplica, previous: [Record]) async throws -> [Record] {
    try replica.validate()
    let bytes = try JSONEncoder().encode(replica)
    guard bytes.count <= 1024 * 1024 else { throw TransferError.invalid }
    let fresh = try await records(cached: previous)
    guard
      fresh.map(\.entry).sorted(by: { $0.id < $1.id })
        == previous.map(\.entry).sorted(by: { $0.id < $1.id })
    else { throw TransferError.conflict }
    try await put(
      name: Self.recordName, bytes: bytes,
      previous: fresh.first { $0.copy.device == replica.device }?.entry)
    let updated = try await records(cached: fresh)
    guard updated.filter({ $0.copy.device == replica.device }).count == 1,
      updated.contains(where: { $0.copy == replica })
    else { throw TransferError.conflict }
    return updated
  }
}
