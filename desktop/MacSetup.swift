import Foundation

/// The listener owns permission and model readiness. Never infer readiness from
/// a preference, a default model name or an earlier Google sync.
struct MacSetup {
  // Wait for the first restore, but keep the checklist usable offline
  // and visible during background syncs. Conflicts take priority.
  static func visible(linked: Bool, conflicts: [String], syncing: Bool, lastSync: Date?) -> Bool {
    linked && conflicts.isEmpty && (lastSync != nil || !syncing)
  }

  enum Action: Equatable {
    case microphone, accessibility, screen, signIn, installCodex
    case pane(String)
  }

  struct Item: Identifiable {
    let id: String
    let title: String
    let detail: String
    let ready: Bool
    let button: String
    let action: Action
  }

  private struct Status: Decodable {
    struct Listener: Decodable { let running: Bool }
    struct Permissions: Decodable {
      let microphone, accessibility: String
      let transcription_model: Bool
    }
    struct Model: Decodable {
      let name: String
      let installed: Bool
      let preparing, error: String?
    }
    let listener: Listener
    let permissions: Permissions
    let model: Model
  }

  enum Codex { case missing, signedOut, signedIn, unknown }

  private struct Settings: Decodable {
    struct Field: Decodable {
      struct Flag: Decodable {
        let enabled: Bool?
        init(from decoder: Decoder) throws {
          enabled = try? decoder.singleValueContainer().decode(Bool.self)
        }
      }
      let key: String
      let value: Flag?
      let available, writable: Bool
    }
    let settings: [Field]
  }

  private let listenerRunning: Bool
  var dictationSummary: String {
    let ready = required.filter(\.ready).count
    guard ready == required.count else { return "Dictation · \(ready) of \(required.count) ready" }
    return listenerRunning
      ? "Dictation is ready"
      : "Dictation listener stopped. Reopen Flow Voice and check again."
  }

  let required: [Item]
  var review: [Item] = []
  var integrations: [Item] = []

  init(
    status: Data, settings: Data? = nil, attention: [String] = [],
    screenAccess: Bool = false, codex: Codex = .unknown,
    hasProject: Bool = false, controller: Bool = false
  ) throws {
    let report = try JSONDecoder().decode(Status.self, from: status)
    listenerRunning = report.listener.running
    let permissions = report.permissions
    let model = report.model
    let loaded =
      permissions.transcription_model && model.installed && model.error == nil
      && model.preparing == nil
    func permission(_ state: String, _ purpose: String) -> String {
      switch state {
      case "ready": return "Access granted."
      case "needs-restart": return "Quit and reopen Flow Voice to finish granting access."
      default: return purpose
      }
    }
    let modelState =
      model.error != nil
      ? "Check the model in the picker."
      : model.preparing != nil
        ? "Preparing…"
        : loaded
          ? "Installed."
          : model.installed ? "Waiting for the model to be ready." : "Download a model to dictate."
    required = [
      Item(
        id: "mic", title: "Microphone",
        detail: permission(permissions.microphone, "Allow Flow Voice to hear your dictation."),
        ready: permissions.microphone == "ready", button: "Allow access", action: .microphone),
      Item(
        id: "ax", title: "Accessibility",
        detail: permission(permissions.accessibility, "Allow text insertion and Computer Use."),
        ready: permissions.accessibility == "ready", button: "Open Settings", action: .accessibility
      ),
      Item(
        id: "model", title: "Speech model", detail: "\(model.name) · \(modelState)",
        ready: loaded, button: "Choose model", action: .pane("models")),
    ]
    guard let settings else { return }
    let fields = try JSONDecoder().decode(Settings.self, from: settings).settings
    guard !fields.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
    func on(_ key: String) -> Bool {
      fields.contains { $0.key == key && $0.available && $0.value?.enabled == true }
    }
    // Drive supplies a hint only. The local schema decides which controls
    // exist. Visiting one never turns on recording or grants a permission.
    let choices = ["labs.local_ocr", "labs.keep_recordings"] + attention.sorted()
    for key in choices where !review.contains(where: { $0.id == key }) {
      guard key.hasPrefix("labs."), let field = fields.first(where: { $0.key == key }),
        field.available, field.writable, let enabled = field.value?.enabled
      else { continue }
      let title: String
      let purpose: String
      switch key {
      case "labs.keep_recordings":
        title = "Keep Recordings"
        purpose = "Save future dictation audio here for History playback."
      case "labs.local_ocr":
        title = "Local OCR"
        purpose = "Read the focused window for dictation context."
      default:
        title = key.dropFirst(5).replacingOccurrences(of: "_", with: " ").capitalized
        purpose = "Review this Lab before enabling it here."
      }
      let state =
        enabled ? "On." : attention.contains(key) ? "On elsewhere, off here." : "Off here."
      review.append(
        Item(
          id: key, title: title, detail: state + " " + purpose,
          ready: enabled, button: "Show in Labs", action: .pane(key)))
    }
    review.append(
      Item(
        id: "screen", title: "Screen Recording",
        detail: screenAccess
          ? "Screen capture access granted."
          : "Needed for Local OCR and optional Computer Use screenshots.",
        ready: screenAccess, button: "Open Settings", action: .screen))
    let codexItem: Item
    switch codex {
    case .missing:
      codexItem = Item(
        id: "codex", title: "Codex CLI", detail: "Install for Ask and AI Transforms.",
        ready: false, button: "Install guide", action: .installCodex)
    case .signedOut, .unknown, .signedIn:
      let info =
        codex == .signedIn
        ? "Signed in on this Mac."
        : codex == .signedOut
          ? "Sign in for Ask and AI Transforms." : "Couldn’t verify the local sign-in."
      codexItem = Item(
        id: "codex", title: "Codex CLI", detail: info,
        ready: codex == .signedIn, button: "Sign in", action: .signIn)
    }
    let canControl = controller && permissions.accessibility == "ready"
    let meetings = on("meetings.enabled")
    let calendar = on("meetings.calendar.connected")
    integrations = [
      codexItem,
      Item(
        id: "ask", title: "Ask project",
        detail: hasProject
          ? "Local project found. Confirm trust in Ask." : "Choose a Git project on this Mac.",
        ready: hasProject, button: "Open Ask", action: .pane("ask")),
      Item(
        id: "computer", title: "Computer Use",
        detail: !controller
          ? "Controller missing. Check the Flow Voice installation."
          : canControl
            ? "Controller available. Review planner and target access."
            : "Grant Accessibility above to control apps.",
        ready: canControl, button: "Open tools", action: .pane("computer")),
      Item(
        id: "meetings", title: "Meetings",
        detail: !meetings
          ? "Off. Open Meetings to set up recording and calendar access."
          : calendar
            ? "Calendar connected. Review recording choices."
            : "Connect a calendar if you want reminders.",
        ready: meetings && calendar, button: "Open Meetings", action: .pane("meetings")),
    ]
  }
}
