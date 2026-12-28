import AppKit
import Security
import SwiftUI

private extension LinkedAccount {
  var query: [String: Any] {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: "app.aihq.flow.voice.drive",
      kSecAttrAccount as String: SettingsStore.digest(binding),
    ]
  }
  func token() throws -> String {
    var query = self.query
    query[kSecReturnData as String] = true
    var item: CFTypeRef?
    guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
      let bytes = item as? Data,
      let value = String(data: bytes, encoding: .utf8), !value.isEmpty
    else { throw TransferError.keychain }
    return value
  }
  func store(_ token: String) throws {
    let attributes =
      [
        kSecValueData as String: Data(token.utf8),
        kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
      ] as [String: Any]
    var result = SecItemUpdate(query as CFDictionary, attributes as CFDictionary)
    if result == errSecItemNotFound {
      result = SecItemAdd(query.merging(attributes) { _, new in new } as CFDictionary, nil)
    }
    guard result == errSecSuccess else { throw TransferError.keychain }
  }
  func remove() throws {
    let result = SecItemDelete(query as CFDictionary)
    guard result == errSecSuccess || result == errSecItemNotFound else {
      throw TransferError.keychain
    }
  }
}

@MainActor
private final class SyncModel: ObservableObject {
  static let shared = SyncModel()
  @Published var busy = false
  @Published var linked = false
  @Published var status = ""
  @Published var account = ""
  @Published var displayName = ""
  let avatar = GoogleAvatar(store: .current)
  @Published var clientReady = false
  @Published var conflicts: [String] = []
  @Published var attention: [String] = []
  @Published var summary = ""
  @Published var lastSync: Date?
  private(set) var badge = GoogleAccountBadge.signedOut
  private var link: LinkedAccount?
  private var session: GoogleSignIn.Session?
  private var coordinator: SettingsCoordinator?
  private var worker: Task<Void, Never>?
  private var timer: Task<Void, Never>?
  private var observed: [Date] = []
  private var next = Date.distantFuture
  private let store = SettingsStore.current

  func start() {
    clientReady = FileManager.default.fileExists(atPath: store.clientSource.path)
    if timer != nil { return }
    do {
      link = try store.read(store.accountFile)
      linked = link != nil
      if let link {
        badge = GoogleAccountBadge.linked
        avatar.restore(for: link)
        next = Date().addingTimeInterval(2)
      } else {
        avatar.clear()
      }
    } catch {
      badge = GoogleAccountBadge.reconnect
      status = "Couldn’t read the linked account. Sign in to reconnect."
    }
    timer = Task { [weak self] in
      while !Task.isCancelled {
        try? await Task.sleep(nanoseconds: 3_000_000_000)
        guard let self, self.linked, !self.busy, self.conflicts.isEmpty else { continue }
        if self.next != .distantFuture
          && (self.observed != self.store.marker || Date() >= self.next)
        {
          self.sync()
        }
      }
    }
  }

  func choose(_ window: NSWindow) {
    let panel = NSOpenPanel()
    panel.canChooseDirectories = false
    panel.allowedContentTypes = [.json]
    panel.prompt = "Use desktop client"
    panel.beginSheetModal(for: window) { result in
      guard result == .OK, let url = panel.url else { return }
      do {
        let bytes = try Data(contentsOf: url)
        _ = try GoogleSignIn.client(bytes)
        try self.store.write(bytes, to: self.store.clientFile)
        self.clientReady = true
        self.status = "Desktop client configured."
      } catch { self.status = TransferError.config.rawValue }
    }
  }

  private func authenticate(_ manual: Bool) async throws -> SettingsDrive {
    if !manual, let session, session.expires.timeIntervalSinceNow > 120 { return session.drive }
    guard let bytes = try? Data(contentsOf: store.clientSource) else { throw TransferError.config }
    let client = try GoogleSignIn.client(bytes)
    let id = SettingsStore.digest(client.client_id)
    let auth: GoogleSignIn.Session
    var previousToken: String?
    if manual {
      auth = try await GoogleSignIn.signIn(client)
    } else {
      guard let link, link.client == id else { throw TransferError.config }
      // Security can wait for a system dialog. Keep the listener and UI
      // responsive and ask for the saved grant only once per renewal.
      status = "Waiting for login Keychain access…"
      let token = try await Task.detached { try link.token() }.value
      previousToken = token
      try Task.checkCancellation()
      status = "Connecting to Google Drive…"
      auth = try await GoogleSignIn.resume(client, token: token)
    }
    try Task.checkCancellation()
    let info = try await auth.drive.account()
    guard !info.permissionId.isEmpty else { throw TransferError.auth }
    let target = LinkedAccount(client: id, user: info.permissionId)
    guard link == nil || link?.binding == target.binding else { throw TransferError.wrongAccount }
    try Task.checkCancellation()
    if previousToken != auth.refresh {
      status = "Saving the Google sign-in in Keychain…"
      try await Task.detached { try target.store(auth.refresh) }.value
    }
    if link == nil {
      do { try store.write(JSONEncoder().encode(target), to: store.accountFile) } catch {
        try? await Task.detached { try target.remove() }.value
        throw TransferError.settings
      }
      FlowMetrics.accountChanged()
    }
    link = target
    displayName = info.displayName?.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ") ?? ""
    account = info.emailAddress ?? ""
    badge = GoogleAccountBadge.connected(displayName.isEmpty ? account : displayName)
    avatar.refresh(for: target, link: info.photoLink, force: manual)
    linked = true
    session = auth
    if coordinator == nil {
      coordinator = SettingsCoordinator(store: store, binding: target.binding)
    }
    return auth.drive
  }

  func sync(signIn: Bool = false, resolve: SyncPlan.Resolution? = nil) {
    guard !busy else { return }
    busy = true
    status = signIn ? "Finish sign-in in your browser…" : "Checking for changes…"
    worker = Task {
      defer {
        busy = false
        worker = nil
      }
      let marker = store.marker
      do {
        let drive = try await authenticate(signIn)
        guard let coordinator else { throw TransferError.auth }
        let result = try await coordinator.run(drive, resolve: resolve)
        conflicts = result.conflicts
        let current = result.profile
        let others = Set(result.snapshot.flatMap { $0.copy.deviceLabs ?? [] })
        attention = others.subtracting(current.localLabs).sorted()
        let labs = current.values.keys.filter { $0.hasPrefix("labs.") }.count
        let modes = current.values.keys.filter { $0.hasPrefix("mode/") }.count
        summary =
          "\(labs) Labs settings  ·  \(modes) app modes  ·  \(current.prompts.count) prompts"
        if result.conflicts.isEmpty,
          let prior = result.snapshot.compactMap({ $0.copy.oldFlowV1 }).first
        {
          summary += "  ·  \(prior.words.formatted()) words from old Flow"
        }
        observed = marker
        next = Date().addingTimeInterval(60)
        if conflicts.isEmpty {
          lastSync = Date()
          status = result.changed ? "Changes synced." : "Up to date."
        } else {
          status = "Choose which version to keep for these conflicting items."
        }
      } catch is CancellationError { status = "Sign-in cancelled." } catch {
        next = Date().addingTimeInterval(60)
        observed = store.marker
        if let issue = error as? TransferError {
          status = issue.rawValue
          if issue == .config { badge = GoogleAccountBadge.reconnect }
          if issue == .auth || issue == .keychain || issue == .wrongAccount {
            if issue == .wrongAccount { avatar.clear() }
            badge = GoogleAccountBadge.reconnect
            session = nil
            next = Date.distantFuture
          }
        } else {
          status = "Couldn’t reach Drive. Flow Voice will retry while signed in."
        }
      }
    }
  }
  func cancel() { if !linked { worker?.cancel() } }
  func signOut() {
    guard !busy else { return }
    busy = true
    status = "Removing the saved sign-in from Keychain…"
    worker = Task {
      defer {
        busy = false
        worker = nil
      }
      do {
        if let link { try await Task.detached { try link.remove() }.value }
        if FileManager.default.fileExists(atPath: store.accountFile.path) {
          try FileManager.default.removeItem(at: store.accountFile)
        }
        FlowMetrics.accountChanged()
        link = nil
        let photoRemoved = avatar.clear()
        session = nil
        coordinator = nil
        linked = false
        badge = GoogleAccountBadge.signedOut
        account = ""
        displayName = ""
        summary = ""
        lastSync = nil
        conflicts = []
        attention = []
        next = Date.distantFuture
        status = photoRemoved
          ? "Signed out. Settings remain on this Mac."
          : "Signed out. Flow couldn’t remove the cached profile photo from this Mac."
      } catch {
        badge = GoogleAccountBadge.reconnect
        status = TransferError.keychain.rawValue
      }
    }
  }
}

private struct GoogleIdentity: View {
  @ObservedObject var avatar: GoogleAvatar
  let name: String
  let email: String

  var body: some View {
    HStack(spacing: 10) {
      Group {
        if let image = avatar.image {
          Image(decorative: image, scale: 2).resizable()
        } else {
          Image(systemName: "person.crop.circle").resizable().foregroundStyle(.secondary)
        }
      }
      .frame(width: 42, height: 42).clipShape(Circle()).accessibilityHidden(true)
      VStack(alignment: .leading, spacing: 2) {
        Text(name.isEmpty ? (email.isEmpty ? "Google Drive" : email) : name).bold()
        if !name.isEmpty && !email.isEmpty && email != name {
          Text(email).font(.callout).foregroundStyle(.secondary)
        }
      }.lineLimit(1)
    }
  }
}

private struct BackupView: View {
  @ObservedObject var model: SyncModel
  weak var window: NSWindow?
  let open: (String) -> Void
  private var setup: Bool {
    MacSetup.visible(
      linked: model.linked, conflicts: model.conflicts, syncing: model.busy,
      lastSync: model.lastSync)
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        Label("Settings sync", systemImage: "arrow.triangle.2.circlepath").font(.title2.bold())
        Spacer()
        if let time = model.lastSync {
          Text("Last synced \(time.formatted(date: .abbreviated, time: .standard))")
            .font(.callout).foregroundStyle(.secondary)
        }
      }
      if model.linked {
        GoogleIdentity(avatar: model.avatar, name: model.displayName, email: model.account)
        if !model.summary.isEmpty { Text(model.summary).foregroundStyle(.secondary) }
        if !model.conflicts.isEmpty {
          ScrollView {
            VStack(alignment: .leading) {
              ForEach(model.conflicts, id: \.self) { key in Text(key) }
            }.frame(maxWidth: .infinity, alignment: .leading)
          }.frame(maxHeight: 95)
          HStack {
            Button("Keep this Mac’s edits") { model.sync(resolve: .local) }
            Button("Use other device’s edits") { model.sync(resolve: .cloud) }
          }.disabled(model.busy)
        }
        HStack {
          Button("Sync now") { model.sync() }.buttonStyle(.borderedProminent)
          Button("Reconnect") { model.sync(signIn: true) }
          Spacer()
          Button("Sign out") { model.signOut() }
        }.disabled(model.busy)
      } else {
        Text(
          "Sign in with the same Google account on each Mac. Google Drive syncs writing styles, saved prompts, vocabulary, shortcuts and supported Labs while Flow Voice is running."
        )
        Text(
          "On first sign-in, saved Drive choices replace matching local settings. New local items are uploaded. Only sign in to the account that should receive these settings."
        ).foregroundStyle(.secondary)
        HStack {
          Button("Sign in with Google") { model.sync(signIn: true) }.disabled(!model.clientReady)
            .buttonStyle(.borderedProminent)
          Button(model.clientReady ? "Change client…" : "Choose desktop client…") {
            if let window { model.choose(window) }
          }
        }.disabled(model.busy)
      }
      Text(
        "Google Sync includes usage totals and any saved reading score. It skips dictation text and recordings."
      ).font(.callout).foregroundStyle(.secondary)
      Divider()
      if setup {
        MacSetupView(
          store: .current, attention: model.attention, syncedAt: model.lastSync, open: open)
        Divider()
      } else if !model.linked {
        Text("Scratchpad drafts, sign-ins and executable rules also stay on this Mac.")
          .font(.callout).foregroundStyle(.secondary)
      }
      HStack {
        if model.busy { ProgressView().controlSize(.small) }
        Text(model.status).font(.callout)
        Spacer()
        Button("Done") {
          model.cancel()
          if let window { window.sheetParent?.endSheet(window) }
        }.keyboardShortcut(.cancelAction)
      }
    }.padding(22).frame(width: 604, height: setup ? 596 : nil)
      .fixedSize(horizontal: false, vertical: true)
  }
}

@_cdecl("flow_sync_start")
@MainActor public func flowSyncStart() { SyncModel.shared.start() }

// Polled by the header. Only the existing sync worker touches Drive and Keychain.
@_cdecl("flow_account_badge")
@MainActor public func flowAccountBadge() -> UInt32 { SyncModel.shared.badge }

@_cdecl("flow_account_photo_revision")
@MainActor public func flowAccountPhotoRevision() -> UInt64 { SyncModel.shared.avatar.revision }

@_cdecl("flow_account_photo")
@MainActor public func flowAccountPhoto(_ bytes: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
  SyncModel.shared.avatar.copyPixels(to: bytes, capacity: capacity)
}

@_cdecl("flow_settings_backup")
@MainActor public func flowSettingsBackup(
  _ navigate: @escaping @convention(c) (UnsafePointer<CChar>) -> Void
) {
  guard let parent = NSApp.keyWindow ?? NSApp.mainWindow, parent.attachedSheet == nil else {
    return
  }
  let model = SyncModel.shared
  model.start()
  let sheet = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: 530, height: 320), styleMask: [.titled],
    backing: .buffered, defer: false)
  sheet.isReleasedWhenClosed = false
  sheet.appearance = parent.appearance
  var destination: String?
  let host = NSHostingView(
    rootView: BackupView(model: model, window: sheet) { [weak sheet] key in
      guard let sheet, let parent = sheet.sheetParent else { return }
      destination = key
      parent.endSheet(sheet)
    })
  host.sizingOptions = [.preferredContentSize, .minSize, .maxSize]
  sheet.contentView = host
  parent.beginSheet(sheet) { _ in
    sheet.contentView = nil
    if let destination { destination.withCString { navigate($0) } }
  }
}
