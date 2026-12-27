import AVFoundation
import AppKit
import SwiftUI

/// No shell, terminal, account details or credentials pass through this view.
/// Codex owns its browser sign-in and credential storage.
private enum SetupCodex {
  static func run(login: Bool) async throws -> MacSetup.Codex {
    let env = desktopEnvironment()
    let paths = (env["PATH"] ?? "").split(separator: ":").map {
      URL(fileURLWithPath: String($0)).appendingPathComponent("codex")
    }
    guard let cli = paths.first(where: { FileManager.default.isExecutableFile(atPath: $0.path) })
    else { return .missing }
    let job = Process()
    job.executableURL = cli
    job.arguments = login ? ["login"] : ["login", "status"]
    job.environment = env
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

struct MacSetupView: View {
  let store: SettingsStore
  let attention: [String]
  let syncedAt: Date?
  let open: (String) -> Void
  @StateObject private var model = MacSetupMonitor()

  private func rows(_ items: [MacSetup.Item], required: Bool = false) -> some View {
    VStack(spacing: 0) {
      ForEach(items) { item in
        if item.id != items.first?.id { Divider().padding(.leading, 38) }
        HStack(spacing: 10) {
          Image(
            systemName: item.ready
              ? "checkmark.circle.fill"
              : required ? "exclamationmark.circle.fill" : "circle"
          )
          .font(.title3).foregroundStyle(item.ready ? Color.green : required ? .orange : .secondary)
          .accessibilityLabel(item.ready ? "Ready" : required ? "Needs setup" : "Optional")
          VStack(alignment: .leading, spacing: 2) {
            Text(item.title).fontWeight(.medium)
            Text(item.detail).font(.callout).foregroundStyle(.secondary)
              .fixedSize(horizontal: false, vertical: true)
          }
          Spacer(minLength: 4)
          if !item.ready || !required && item.action != .signIn && item.action != .screen {
            Button(item.button) { model.perform(item.action, open: open) }
              .accessibilityIdentifier("setup-" + item.id)
              .accessibilityHint(item.title)
              .disabled(item.action == .signIn && model.login != nil)
          }
        }.padding(.horizontal, 12).padding(.vertical, 9)
      }
    }.background(.background.opacity(0.65), in: RoundedRectangle(cornerRadius: 10))
      .overlay(RoundedRectangle(cornerRadius: 10).stroke(.quaternary))
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 9) {
      HStack {
        Text("Finish setting up this Mac").font(.title3.bold())
        Spacer()
        if model.checking { ProgressView().controlSize(.small) }
        Button("Check again") { model.refresh += 1 }.disabled(model.checking)
      }
      if !model.message.isEmpty {
        Text(model.message).font(.callout).foregroundStyle(.secondary).fixedSize(
          horizontal: false, vertical: true)
      }
      if let report = model.report {
        ScrollView {
          VStack(alignment: .leading, spacing: 9) {
            Text(report.dictationSummary).font(.headline)
            rows(report.required, required: true)
            Text("Recording and screen access").font(.headline).padding(.top, 6)
            Text("Optional on this Mac. Review these choices before enabling them.")
              .font(.callout).foregroundStyle(.secondary)
            rows(report.review)
            Text("Optional tools").font(.headline).padding(.top, 6)
            rows(report.integrations)
            Text("Return to General → Settings sync with Google to check your progress.")
              .font(.callout).foregroundStyle(.secondary)
          }.padding(.trailing, 10).padding(.vertical, 3)
        }
      } else {
        Spacer(minLength: 0)
      }
    }
    .task(id: model.refresh) { await model.inspectMac(store: store, attention: attention) }
    .onChange(of: syncedAt) { _, _ in model.refresh += 1 }
    .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification))
    { _ in
      if model.login == nil { model.refresh += 1 }
    }
    .onDisappear { model.login?.cancel() }
  }

}

@MainActor
final class MacSetupMonitor: ObservableObject {
  @Published var report: MacSetup?
  @Published var refresh = 0
  @Published var checking = false
  @Published var login: Task<Void, Never>?
  @Published var message = ""

  func inspectMac(store: SettingsStore, attention: [String]) async {
    checking = true
    if login == nil { message = "" }
    let project = UserDefaults.standard.string(forKey: "project")
    let executable = store.executable
    let folder = store
    do {
      let (reports, controller, hasProject) = try await Task.detached {
        let controller = executable.deletingLastPathComponent().appendingPathComponent(
          "flow-control")
        return (
          try folder.setupReports(), FileManager.default.isExecutableFile(atPath: controller.path),
          project.map { Self.hasGitProject($0) } ?? false
        )
      }.value
      try Task.checkCancellation()
      let codex = (try? await SetupCodex.run(login: false)) ?? .unknown
      try Task.checkCancellation()
      report = try MacSetup(
        status: reports.status, settings: reports.settings, attention: attention,
        screenAccess: CGPreflightScreenCaptureAccess(), codex: codex,
        hasProject: hasProject, controller: controller)
    } catch {
      guard !Task.isCancelled else { return }
      report = nil
      message = "Couldn’t check this Mac. Wait for the Flow Voice listener, then check again."
    }
    checking = false
  }

  nonisolated private static func hasGitProject(_ path: String) -> Bool {
    guard path.hasPrefix("/"), FileManager.default.fileExists(atPath: path) else { return false }
    var folder = URL(fileURLWithPath: path).standardizedFileURL
    while folder.path != "/" {
      if FileManager.default.fileExists(atPath: folder.appendingPathComponent(".git").path) {
        return true
      }
      folder.deleteLastPathComponent()
    }
    return false
  }

  private func visit(_ link: String) {
    guard let url = URL(string: link), NSWorkspace.shared.open(url) else {
      message = "Couldn’t open the requested settings. Try opening them manually."
      return
    }
  }

  func perform(_ action: MacSetup.Action, open: (String) -> Void) {
    let privacy = "x-apple.systempreferences:com.apple.preference.security?Privacy_"
    switch action {
    case .pane(let name): open(name)
    case .microphone:
      if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
        Task {
          _ = await AVCaptureDevice.requestAccess(for: .audio)
          refresh += 1
        }
      } else {
        visit(privacy + "Microphone")
      }
    case .accessibility:
      if !AXIsProcessTrusted() {
        let options = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true]
        _ = AXIsProcessTrustedWithOptions(options as CFDictionary)
      }
      visit(privacy + "Accessibility")
    case .screen:
      if CGRequestScreenCaptureAccess() { refresh += 1 } else { visit(privacy + "ScreenCapture") }
    case .installCodex: visit("https://developers.openai.com/codex/cli/")
    case .signIn:
      guard login == nil else { return }
      message = "Finish signing in to Codex in your browser."
      login = Task {
        defer { login = nil }
        let result = try? await SetupCodex.run(login: true)
        guard !Task.isCancelled else { return }
        if result == .signedIn {
          refresh += 1
        } else {
          message = "Codex sign-in didn’t finish. Check your browser and try again."
        }
      }
    }
  }
}
