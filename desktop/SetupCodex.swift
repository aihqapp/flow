import Foundation

/// Use the executable returned by the provider catalog. Codex owns its
/// browser sign-in and credential storage.
enum SetupCodex {
  static func run(_ path: String?, login: Bool) async throws -> MacSetup.CLI {
    guard let path, path.hasPrefix("/"), FileManager.default.isExecutableFile(atPath: path)
    else { return .missing }
    let cli = URL(fileURLWithPath: path)
    let job = Process()
    job.executableURL = cli
    job.arguments = login ? ["login"] : ["login", "status"]
    job.environment = desktopEnvironment()
    job.currentDirectoryURL = FileManager.default.homeDirectoryForCurrentUser
    job.standardInput = FileHandle.nullDevice
    job.standardOutput = FileHandle.nullDevice
    job.standardError = FileHandle.nullDevice
    try Task.checkCancellation()
    try job.run()
    defer { if job.isRunning { job.terminate() } }
    let deadline = ContinuousClock.now.advanced(by: .seconds(login ? 180 : 5))
    while job.isRunning {
      if ContinuousClock.now >= deadline { return .unknown }
      try await Task.sleep(for: .milliseconds(100))
    }
    guard job.terminationReason == .exit else { return .unknown }
    switch job.terminationStatus {
    case 0: return .signedIn
    case 1: return .signedOut
    default: return .unknown
    }
  }
}
