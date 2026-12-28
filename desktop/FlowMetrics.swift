import Foundation

private extension UsageTotals {
  mutating func add(_ other: Self) {
    words += other.words
    dictations += other.dictations
    audioMs += other.audioMs
  }
}

private extension UsageReplica {
  // Replayed writes and older checkpoints for one source overlap completely.
  mutating func restore(_ copy: Self) {
    if copy.total.dictations > total.dictations { total = copy.total }
    if copy.day > day || (copy.day == day && copy.today.dictations > today.dictations) {
      day = copy.day
      today = copy.today
    }
    if (copy.accuracy?.measuredAt ?? 0) > (accuracy?.measuredAt ?? 0) {
      accuracy = copy.accuracy
    }
  }

  // Only for disjoint sources. Day numbers refer to the local calendar at capture.
  mutating func add(_ other: Self) {
    total.add(other.total)
    if day < other.day {
      day = other.day
      today = UsageTotals()
    }
    if day == other.day { today.add(other.today) }
    if (other.accuracy?.measuredAt ?? 0) > (accuracy?.measuredAt ?? 0) {
      accuracy = other.accuracy
    }
  }
}

// Aggregates are independent of expiring History and Labs files. Each account
// owns a source on this Mac and a read-only cache of other Macs' contributions.
enum FlowMetrics {
  private struct Ledger: Codable, Equatable {
    // Hold the initial History import apart until the first Drive exchange.
    // The import can overlap a recovered replica. New offline work cannot.
    var imported: UsageReplica?
    var oldFlowV1: OldFlowTotals?
    var local = UsageReplica()
    var peers: [String: UsageReplica] = [:]
  }

  private struct State: Codable, Equatable {
    var seeded = false
    var hideShortcut = false
    var ledgers: [String: Ledger] = [:]
  }

  private static let lock = NSLock()
  private static var generation: UInt64 = 0
  private static let unlinked = "local"

  static func accountChanged() { lock.withLock { generation &+= 1 } }
  static var revision: UInt64 { lock.withLock { generation } }

  private static func access<T>(
    _ store: SettingsStore, binding: String? = nil, _ body: (inout State, String) throws -> T
  ) throws -> T {
    try lock.withLock {
      let file = store.folder.appendingPathComponent("flow-metrics.json")
      let account: LinkedAccount? = try store.read(store.accountFile)
      let key = (binding ?? account?.binding)
        .map(SettingsStore.digest) ?? unlinked
      let previous: State = try store.read(file) ?? State()
      var state = previous
      let result = try body(&state, key)
      if state != previous {
        try store.write(JSONEncoder().encode(state), to: file)
        generation &+= 1
      }
      return result
    }
  }

  static func seed(store: SettingsStore, day: Int64, total: UsageTotals, today: UsageTotals) throws {
    try access(store) { state, key in
      guard !state.seeded else { return }
      if total.dictations > 0 {
        let prior = UsageReplica(total: total, day: day, today: today)
        try prior.validate()
        if var recovered = state.ledgers[key], recovered.local.total.dictations > 0 {
          // With History off at launch, Drive may have recovered this Mac's
          // source before the first seed. The retained rows overlap it.
          recovered.local.restore(prior)
          state.ledgers[key] = recovered
        } else {
          state.ledgers[key, default: Ledger()].imported = prior
        }
      }
      state.seeded = true
    }
  }

  static func record(store: SettingsStore, day: Int64, words: UInt64, audioMs: UInt64) throws {
    let row = UsageTotals(words: words, dictations: 1, audioMs: audioMs)
    try access(store) { state, key in
      var local = state.ledgers[key]?.local ?? UsageReplica()
      local.add(UsageReplica(total: row, day: day, today: row))
      try local.validate()
      state.ledgers[key, default: Ledger()].local = local
      state.seeded = true
    }
  }

  static func reconcileOldFlow(
    store: SettingsStore, binding: String, copies: [OldFlowTotals]
  ) throws -> OldFlowTotals? {
    try access(store, binding: binding) { state, key in
      var baseline = state.ledgers[key]?.oldFlowV1
      try baseline?.validate()
      for copy in copies {
        try copy.validate()
        if let baseline, baseline != copy { throw TransferError.oldFlowConflict }
        baseline = copy
      }
      if let baseline { state.ledgers[key, default: Ledger()].oldFlowV1 = baseline }
      return baseline
    }
  }

  static func summary(store: SettingsStore, day: Int64, binding: String? = nil) throws -> UsageReplica {
    try access(store, binding: binding) { state, key in
      let ledger = state.ledgers[key] ?? Ledger()
      var value = ledger.local
      try value.validate()
      if let baseline = ledger.oldFlowV1 {
        try baseline.validate()
        value.total.add(UsageTotals(words: baseline.words, audioMs: baseline.audioMs))
      }
      if let prior = ledger.imported {
        try prior.validate()
        value.add(prior)
      }
      if value.day != day { value.today = UsageTotals() }
      value.day = day
      guard ledger.peers.count <= 64 else { throw TransferError.invalid }
      for var peer in ledger.peers.values {
        try peer.validate()
        if peer.day != day {
          peer.today = UsageTotals()
          peer.day = day
        }
        value.add(peer)
      }
      return value
    }
  }

  static func saveAccuracy(store: SettingsStore = .current, percent: Int) throws {
    try access(store) { state, key in
      guard (0...100).contains(percent) else { throw TransferError.invalid }
      state.ledgers[key, default: Ledger()].local.accuracy = AccuracyResult(
        percent: percent, measuredAt: UInt64(Date().timeIntervalSince1970 * 1_000))
    }
  }

  static func hidden(store: SettingsStore = .current) -> Bool {
    (try? access(store) { state, _ in state.hideShortcut }) ?? false
  }

  static func dismiss(store: SettingsStore = .current) {
    try? access(store) { state, _ in state.hideShortcut = true }
  }

  static func needsSeed(store: SettingsStore = .current) -> Bool {
    (try? access(store) { state, _ in !state.seeded }) ?? false
  }

  static func exchange(
    store: SettingsStore, binding: String, peers: [UsageReplica], mine: UsageReplica?
  ) throws -> UsageReplica? {
    try access(store, binding: binding) { state, key in
      guard peers.count <= 64 else { throw TransferError.invalid }
      var ledger = state.ledgers[key] ?? Ledger()
      try ledger.local.validate()
      // Unlinked work is claimed once. A later login to another account
      // cannot inherit this account's totals, scores or downloaded sources.
      if let pending = state.ledgers.removeValue(forKey: unlinked) {
        try pending.local.validate()
        ledger.local.add(pending.local)
        ledger.imported = pending.imported ?? ledger.imported
      }
      if var known = mine, known.source != ledger.local.source {
        try known.validate()
        if let prior = ledger.imported {
          try prior.validate()
          known.restore(prior)
        }
        known.add(ledger.local)
        ledger.local = known
      } else if let prior = ledger.imported {
        try prior.validate()
        ledger.local.add(prior)
      }
      ledger.imported = nil
      for copy in peers {
        try copy.validate()
        if copy.source == ledger.local.source {
          ledger.local.restore(copy)
        } else {
          ledger.peers[copy.source, default: copy].restore(copy)
        }
      }
      ledger.peers[ledger.local.source] = nil
      guard ledger.peers.count <= 64 else { throw TransferError.invalid }
      try ledger.local.validate()
      let contributes = ledger.local.total.dictations > 0 || ledger.local.accuracy != nil
      if contributes || !ledger.peers.isEmpty { state.ledgers[key] = ledger }
      return contributes ? ledger.local : nil
    }
  }
}

// The Rust bridge exchanges only numbers. The UI polls the in-memory
// generation before requesting data.
@_cdecl("flow_metrics_revision")
public func flowMetricsRevision() -> UInt64 { FlowMetrics.revision }

@_cdecl("flow_metrics_needs_seed")
public func flowMetricsNeedsSeed() -> Bool { FlowMetrics.needsSeed() }

@_cdecl("flow_metrics_seed")
public func flowMetricsSeed(_ day: Int64, _ counts: UnsafePointer<UInt64>) -> Bool {
  do {
    try FlowMetrics.seed(
      store: .current, day: day,
      total: UsageTotals(words: counts[0], dictations: counts[1], audioMs: counts[2]),
      today: UsageTotals(words: counts[3], dictations: counts[4], audioMs: counts[5]))
    return true
  } catch { return false }
}

@_cdecl("flow_metrics_record")
public func flowMetricsRecord(_ day: Int64, _ words: UInt64, _ audioMs: UInt64) -> Bool {
  do {
    try FlowMetrics.record(store: .current, day: day, words: words, audioMs: audioMs)
    return true
  } catch { return false }
}

@_cdecl("flow_metrics_snapshot")
public func flowMetricsSnapshot(_ day: Int64, _ result: UnsafeMutablePointer<UInt64>) -> Bool {
  let store = SettingsStore.current
  guard let value = try? FlowMetrics.summary(store: store, day: day) else { return false }
  result[0] = value.total.words
  result[1] = value.total.dictations
  result[2] = value.total.audioMs
  result[3] = value.today.words
  result[4] = value.today.dictations
  result[5] = value.today.audioMs
  result[6] = FileManager.default.fileExists(atPath: store.accountFile.path) ? 1 : 0
  return true
}

@_cdecl("flow_home_tip_hidden")
public func flowHomeTipHidden() -> Bool { FlowMetrics.hidden() }

@_cdecl("flow_home_dismiss")
public func flowHomeDismiss() { FlowMetrics.dismiss() }

@_cdecl("flow_home_name")
public func flowHomeName(_ bytes: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
  guard let name = NSFullUserName().split(whereSeparator: { $0.isWhitespace }).first,
    name.utf8.count <= capacity else { return 0 }
  for (index, byte) in name.utf8.enumerated() { bytes[index] = byte }
  return name.utf8.count
}
