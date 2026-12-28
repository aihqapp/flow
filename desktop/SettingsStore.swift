import AppKit
import CryptoKit
import Foundation

// The refresh token remains in the login Keychain on this Mac. The file
// contains only an account binding, never a usable grant.
struct LinkedAccount: Codable, Sendable {
  let client: String
  let user: String
  var binding: String { client + "/" + user }
}

// All files belong to this installation. No application data from another
// profile or cloud path is used as a filename.
struct SettingsStore {
  let folder: URL
  let executable: URL

  static var current: Self {
    let root =
      ProcessInfo.processInfo.environment["FLOW_ENGINE_DIR"].map { URL(fileURLWithPath: $0) }
      ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
      .appendingPathComponent("aihqapp/flow/engine")
    return Self(folder: root, executable: Bundle.main.executableURL!)
  }

  var prompts: URL { folder.appendingPathComponent("transform-prompts.json") }
  var clientFile: URL { folder.appendingPathComponent("google-desktop.json") }
  var clientSource: URL {
    if FileManager.default.fileExists(atPath: clientFile.path)
      || ProcessInfo.processInfo.environment["FLOW_ENGINE_DIR"] != nil
    {
      return clientFile
    }
    return Bundle.main.url(forResource: "google-desktop", withExtension: "json") ?? clientFile
  }
  var accountFile: URL { folder.appendingPathComponent("sync-account.json") }
  var marker: [Date] {
    ["settings.json", "transform-prompts.json", "flow-metrics.json"].map { name in
      (try? folder.appendingPathComponent(name).resourceValues(forKeys: [
        .contentModificationDateKey
      ]).contentModificationDate) ?? .distantPast
    }
  }
  func read<T: Decodable>(_ path: URL) throws -> T? {
    guard FileManager.default.fileExists(atPath: path.path) else { return nil }
    let meta = try path.resourceValues(forKeys: [
      .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey,
    ])
    guard meta.isRegularFile == true, meta.isSymbolicLink != true,
      (meta.fileSize ?? 0) < 8 * 1024 * 1024
    else { throw TransferError.invalid }
    return try JSONDecoder().decode(T.self, from: Data(contentsOf: path))
  }

  func write(_ data: Data, to path: URL) throws {
    let manager = FileManager.default
    try manager.createDirectory(
      at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    let staged = folder.appendingPathComponent(UUID().uuidString)
    defer { try? manager.removeItem(at: staged) }
    guard
      manager.createFile(
        atPath: staged.path, contents: data, attributes: [.posixPermissions: 0o600]),
      Darwin.rename(staged.path, path.path) == 0
    else { throw TransferError.settings }
  }

  static func digest(_ value: String) -> String {
    SHA256.hash(data: Data(value.utf8)).map { String(format: "%02x", $0) }.joined()
  }
  func state(_ binding: String) -> URL {
    folder.appendingPathComponent("sync-" + Self.digest(binding) + ".json")
  }

  // Starting the child first prevents a large dictionary from filling the input pipe.
  func setupReports() throws -> (status: Data, settings: Data) {
    (try command(status: true), try command())
  }

  private func command(_ changes: [String: Any]? = nil, status: Bool = false) throws -> Data {
    guard executable.lastPathComponent == "FlowVoice" else { throw TransferError.settings }
    let job = Process()
    let output = Pipe()
    let input = Pipe()
    job.executableURL = executable
    var env = ProcessInfo.processInfo.environment
    env["FLOW_ENGINE_DIR"] = folder.path
    job.environment = env
    job.standardOutput = output
    job.standardError = FileHandle.nullDevice
    job.standardInput = input
    job.arguments = status ? ["status", "--json"]
      : changes == nil ? ["settings", "list", "--json"] : ["settings", "apply", "-", "--json"]
    let payload = try changes.map { try JSONSerialization.data(withJSONObject: $0) }
    try job.run()
    defer {
      if job.isRunning { job.terminate() }
      job.waitUntilExit()
    }
    if let payload { try input.fileHandleForWriting.write(contentsOf: payload) }
    try input.fileHandleForWriting.close()
    let result = output.fileHandleForReading.readDataToEndOfFile()
    job.waitUntilExit()
    guard job.terminationStatus == 0 else { throw TransferError.settings }
    return result
  }
  func load() async throws -> PortableProfile {
    try await Task.detached {
      try PortableProfile(data: command(), prompts: read(prompts) ?? [:])
    }.value
  }

  @MainActor func apply(_ target: Preferences, over profile: PortableProfile, binding: String)
    async throws -> PortableProfile
  {
    let patch = try profile.patch(target)
    let next = PortableProfile.promptList(target)
    if patch.isEmpty && next == profile.prompts { return profile }
    let current = try await load()
    guard current.values == profile.values else { throw TransferError.conflict }
    try Task.checkCancellation()
    let backup = folder.appendingPathComponent("before-sync-" + Self.digest(binding) + ".json")
    try write(JSONEncoder().encode(profile.values), to: backup)
    if !patch.isEmpty { _ = try await Task.detached { try command(patch) }.value }
    if next != profile.prompts {
      // Flow's prompt editor saves on this same main thread.
      let previous: [String: String] = try read(prompts) ?? [:]
      guard previous == profile.prompts else { throw TransferError.conflict }
      try write(JSONEncoder().encode(next), to: prompts)
      promptRevision &+= 1
    }
    let result = try await load()
    for (key, value) in target where result.values[key] != value {
      throw TransferError.settings
    }
    guard result.prompts == next else { throw TransferError.conflict }
    return result
  }
}

@MainActor private var promptRevision: UInt64 = 0
@_cdecl("flow_prompt_revision")
@MainActor public func flowPromptRevision() -> UInt64 { promptRevision }

struct SyncCheckpoint: Codable {
  var device = UUID().uuidString
  var baseline: Revisions = [:]
}

struct SyncResult {
  let conflicts: [String]
  let profile: PortableProfile
  let snapshot: [SettingsDrive.Record]
  let changed: Bool
}

@MainActor
final class SettingsCoordinator {
  let store: SettingsStore
  let binding: String
  private var cached: [SettingsDrive.Record] = []
  private var reviewed: [SettingsDrive.Entry]?
  private var reviewedLocal: Preferences?
  init(store: SettingsStore, binding: String) {
    self.store = store
    self.binding = binding
  }

  func run(_ drive: SettingsDrive, resolve: SyncPlan.Resolution? = nil) async throws -> SyncResult {
    let path = store.state(binding)
    var checkpoint = try store.read(path) ?? SyncCheckpoint()
    guard UUID(uuidString: checkpoint.device) != nil else { throw TransferError.invalid }
    let local = try await store.load()
    var records = try await drive.records(cached: cached)
    try Task.checkCancellation()
    let entries = records.map(\.entry).sorted { $0.id < $1.id }
    if resolve != nil && (reviewed != entries || reviewedLocal != local.values) {
      throw TransferError.conflict
    }
    var inputs = local.values
    if records.isEmpty, checkpoint.baseline.isEmpty, let legacy = try await drive.legacy() {
      for (key, value) in legacy where inputs[key] != nil { inputs[key] = value }
    }
    var plan = try SyncPlan.build(
      device: checkpoint.device, local: inputs, base: checkpoint.baseline,
      replicas: records.map(\.copy), resolve: resolve)
    if !plan.conflicts.isEmpty {
      reviewed = entries
      reviewedLocal = local.values
      return SyncResult(
        conflicts: plan.conflicts, profile: local, snapshot: records, changed: false)
    }
    reviewed = nil
    reviewedLocal = nil
    guard !plan.values.isEmpty else { throw TransferError.invalid }
    let deviceLabs = local.localLabs.sorted()
    if plan.outgoing.deviceLabs != deviceLabs {
      plan.outgoing.deviceLabs = deviceLabs
      plan.publish = true
    }
    let baseline = try FlowMetrics.reconcileOldFlow(
      store: store, binding: binding, copies: records.compactMap { $0.copy.oldFlowV1 })
    if plan.outgoing.oldFlowV1 != baseline {
      plan.outgoing.oldFlowV1 = baseline
      plan.publish = true
    }
    // Each Mac writes only its contribution. Import the other sources for
    // Home, never as preference edits or as part of this Mac's word count.
    if let usage = try FlowMetrics.exchange(
      store: store, binding: binding, peers: records.compactMap { $0.copy.usage },
      mine: plan.outgoing.usage
    ), usage != plan.outgoing.usage {
      plan.outgoing.usage = usage
      plan.publish = true
    }
    if plan.publish {
      // Persist our identity before the first network write so a retry uses the same device.
      if !FileManager.default.fileExists(atPath: path.path) {
        try store.write(JSONEncoder().encode(checkpoint), to: path)
      }
      try Task.checkCancellation()
      records = try await drive.publish(plan.outgoing, previous: records)
    }
    try Task.checkCancellation()
    let actual = try await store.apply(plan.values, over: local, binding: binding)
    if checkpoint.baseline != plan.baseline {
      checkpoint.baseline = plan.baseline
      try store.write(JSONEncoder().encode(checkpoint), to: path)
    }
    cached = records
    return SyncResult(
      conflicts: [], profile: actual, snapshot: records,
      changed: plan.publish || actual.values != local.values)
  }
}
