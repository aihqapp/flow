import Foundation

@main struct FlowMetricsTest {
  static func main() throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: folder) }
    let store = SettingsStore(folder: folder, executable: Bundle.main.executableURL!)
    let day: Int64 = 20_815
    let earlier = UsageTotals(words: 1_083, dictations: 36, audioMs: 538_501)
    let today = UsageTotals(words: 327, dictations: 15, audioMs: 177_211)
    try FlowMetrics.seed(store: store, day: day, total: earlier, today: today)
    try FlowMetrics.record(store: store, day: day, words: 5, audioMs: 1_500)
    // A restart with a smaller History must neither subtract nor recount.
    try FlowMetrics.seed(store: store, day: day, total: today, today: today)
    let read = try FlowMetrics.summary(store: store, day: day)
    precondition(read.total == UsageTotals(words: 1_088, dictations: 37, audioMs: 540_001))
    precondition(read.today == UsageTotals(words: 332, dictations: 16, audioMs: 178_711))
    let later = try FlowMetrics.summary(store: store, day: day + 401)
    precondition(later.total == read.total && later.today == UsageTotals())

    let remote = UsageReplica(total: today, day: day, today: today)
    guard let local = try FlowMetrics.exchange(
      store: store, binding: "first", peers: [remote], mine: nil
    ) else { print("Missing local contribution"); exit(1) }
    precondition(local.total == read.total)
    // A lost settings checkpoint can give one source a second Drive file.
    let seen = [local, remote, remote]
    let retry = try FlowMetrics.exchange(store: store, binding: "first", peers: seen, mine: local)
    precondition(retry == local)
    let merged = try FlowMetrics.summary(store: store, day: day, binding: "first")
    precondition(merged.total.words == 1_415 && merged.today.words == 659)
    let unrelated = try FlowMetrics.exchange(store: store, binding: "second", peers: [], mine: nil)
    precondition(unrelated == nil)
    let signedOut = try FlowMetrics.summary(store: store, day: day)
    precondition(signedOut.total == UsageTotals())
    let original = try FlowMetrics.summary(store: store, day: day, binding: "first")
    precondition(original == merged)

    // The previous app only stored lifetime words and speech time.
    // Its single account-wide baseline is separate from device counters.
    let prior = OldFlowTotals(words: 900, audioMs: 65_000)
    let legacy = try FlowMetrics.reconcileOldFlow(
      store: store, binding: "first", copies: [prior, prior])
    precondition(legacy == prior)
    let retained = try FlowMetrics.summary(store: store, day: day, binding: "first")
    precondition(retained.total == UsageTotals(words: 2_315, dictations: 52, audioMs: 782_212))
    precondition(retained.today == merged.today)
    let next = try FlowMetrics.summary(store: store, day: day + 1, binding: "first")
    precondition(next.today == UsageTotals() && next.total == retained.total)
    let untouched = try FlowMetrics.summary(store: store, day: day, binding: "second")
    precondition(untouched.total == UsageTotals())
    for copy in [OldFlowTotals(words: 901, audioMs: 66_000), OldFlowTotals(words: 0, audioMs: 1)] {
      do {
        _ = try FlowMetrics.reconcileOldFlow(store: store, binding: "first", copies: [copy])
        fatalError("Accepted a different or invalid snapshot")
      } catch let error as TransferError {
        precondition(error == (copy.words == 0 ? .invalid : .oldFlowConflict))
      }
      let after = try FlowMetrics.summary(store: store, day: day, binding: "first")
      precondition(after == retained)
    }

    // The Google binding and Drive checkpoint survived a lost metrics file.
    // A recovered History overlaps the cloud total, but new offline work doesn't.
    let recovered = SettingsStore(folder: folder.appendingPathComponent("recovered"),
                                  executable: store.executable)
    try recovered.write(Data(#"{"client":"demo","user":"one"}"#.utf8), to: recovered.accountFile)
    try FlowMetrics.seed(store: recovered, day: day, total: today, today: today)
    try FlowMetrics.record(store: recovered, day: day, words: 12, audioMs: 1_500)
    let restored = try FlowMetrics.exchange(
      store: recovered, binding: "demo/one", peers: [local], mine: local)
    guard restored?.total.words == 1_100, restored?.today.words == 344 else {
      print("Offline work lost during recovery")
      exit(1)
    }
    // History was disabled at startup, so the account was restored first.
    let late = SettingsStore(folder: folder.appendingPathComponent("late"), executable: store.executable)
    try late.write(Data(#"{"client":"demo","user":"one"}"#.utf8), to: late.accountFile)
    _ = try FlowMetrics.exchange(store: late, binding: "demo/one", peers: [local], mine: local)
    try FlowMetrics.seed(store: late, day: day, total: today, today: today)
    let initial = try FlowMetrics.summary(store: late, day: day)
    guard initial.total == read.total, initial.today == read.today else {
      print("History was counted a second time after restore")
      exit(1)
    }
    let again = try FlowMetrics.exchange(store: late, binding: "demo/one", peers: [local], mine: local)
    precondition(again == local)
  }
}
