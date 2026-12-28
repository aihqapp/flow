import AppKit

// Offline maintenance command. Accept only counters, never a profile, grant,
// transcript or path. Stop the app so it cannot write its ledger concurrently.
@main struct ImportTotals {
  static func main() {
    do {
      let args = CommandLine.arguments
      guard args.count == 3, let words = UInt64(args[1]), let speech = UInt64(args[2]) else {
        fail("Usage: import-totals WORDS SPEECH_MILLISECONDS")
      }
      guard NSRunningApplication.runningApplications(
        withBundleIdentifier: "app.aihq.flow.voice"
      ).isEmpty else { fail("Quit Flow Voice before importing.") }
      let store = SettingsStore.current
      guard let account: LinkedAccount = try store.read(store.accountFile),
        let checkpoint: SyncCheckpoint = try store.read(store.state(account.binding)),
        !checkpoint.baseline.isEmpty
      else { fail("Complete Google Sync before importing.") }
      let before = try FlowMetrics.summary(store: store, day: 0)
      let copy = OldFlowTotals(words: words, audioMs: speech)
      _ = try FlowMetrics.reconcileOldFlow(store: store, binding: account.binding, copies: [copy])
      let after = try FlowMetrics.summary(store: store, day: 0)
      print(before == after ? "Already imported." : "Imported once.")
      print("Lifetime words \(after.total.words), speech milliseconds \(after.total.audioMs).")
    } catch let error as TransferError {
      fail(error.rawValue)
    } catch {
      fail("Couldn’t read or save the linked account’s usage totals.")
    }
  }

  static func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
  }
}
