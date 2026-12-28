import Combine
import Foundation

extension AIProvider {
    var modelName: String {
        let id = model.flatMap { $0.isEmpty ? nil : $0 } ?? defaultModel ?? ""
        guard !id.isEmpty else { return "CLI default" }
        return modelLabels?[id] ?? id
    }

    var effortName: String {
        if let effort, !effort.isEmpty { return effort }
        return defaultEffort ?? ""
    }

    var summary: String {
        guard selectable else { return label + (installed ? " · Unavailable" : " · Not installed") }
        if optionsInvalid == true { return label + " · Invalid settings" }
        let values = [label, modelName, effortName]
        return values.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    func validModelID(_ value: String) -> Bool {
        guard value.utf8.count <= 120, value.last != " ",
              id == "agy" || !value.contains(" "),
              id == "opencode" ? value.contains("/") : !value.contains("#"),
              value.components(separatedBy: "/").allSatisfy({ !["", ".", ".."].contains($0) }) else { return false }
        let pattern = #"\A[A-Za-z0-9][A-Za-z0-9 .:/()@+\[\]#_-]*\z"#
        return value.range(of: pattern, options: .regularExpression) != nil
    }
}

/// The desktop helper owns discovery and the saved preference. Use its response
/// for both the label shown before Send and the ID included in the request.
@MainActor
final class AIProviderStore: ObservableObject {
    struct Catalog: Equatable {
        let selected: AIProvider?
        let choices: [AIProvider]

        init?(_ event: DesktopEvent) {
            guard event.event == .providers, let choices = event.providers,
                  Set(choices.map(\.id)).count == choices.count,
                  let selection = event.selected
            else { return nil }
            self.choices = choices
            self.selected = choices.first(where: { $0.id == selection })
        }

        var codex: AIProvider? { choices.first(where: \.supportsThreads) }
    }

    static let shared = AIProviderStore()
    @Published private(set) var catalog: Catalog?
    @Published private(set) var busy = false
    @Published private(set) var error: String?
    @Published private(set) var feedback: String?
    private(set) var refreshingID: String?
    private(set) var revision: UInt64 = 0
    private let bridge: Bridge

    init(executable: URL? = nil) {
        bridge = Bridge(executable: executable)
    }

    /// The General pane polls this value. Only the first read starts discovery.
    func currentLabel() -> String {
        if let catalog { return catalog.selected?.summary ?? "Choose a CLI" }
        if error != nil { return "Check providers" }
        if !busy { refresh() }
        return "Checking…"
    }

    func refresh() { request([:]) }

    func refresh(_ provider: AIProvider) {
        guard catalog?.choices.contains(provider) == true else { return }
        request(["refresh": provider.id], provider)
    }

    func select(_ provider: AIProvider) {
        guard provider.selectable, catalog?.choices.contains(provider) == true,
              catalog?.selected?.id != provider.id else { return }
        request(["select": provider.id], provider)
    }

    func configure(_ provider: AIProvider, model: String, effort: String) {
        guard provider.selectable, catalog?.choices.contains(provider) == true,
              provider.optionsInvalid == true || model != (provider.model ?? "") || effort != (provider.effort ?? ""),
              model.isEmpty || provider.models?.contains(model) == true ||
                (provider.customModel == true && provider.validModelID(model)),
              effort.isEmpty || provider.efforts?.contains(effort) == true else { return }
        request(["configure": provider.id, "model": model, "effort": effort], provider)
    }

    private func request(_ changes: [String: String], _ provider: AIProvider? = nil) {
        guard !busy else { return }
        refreshingID = changes["refresh"]
        busy = true
        error = nil
        feedback = refreshingID == nil ? nil : "Checking \(provider?.label ?? "CLI")…"
        var request = changes
        request["op"] = "providers"
        bridge.start(request) { [weak self] event in
            guard let self else { return }
            defer {
                self.refreshingID = nil
                self.busy = false
            }
            let next = Catalog(event)
            let row = next?.choices.first { $0.id == provider?.id }
            // The helper can clear a carried-over effort when the model changes.
            let reset = event.effortReset == true && row?.effort == "" && changes["model"] != provider?.model
            let saved = changes["configure"] == nil ||
                (row?.optionsInvalid != true && row?.model == changes["model"] && (row?.effort == changes["effort"] || reset))
            guard let next, saved, provider == nil || row != nil,
                  changes["select"] == nil || next.selected?.id == changes["select"] else {
                self.feedback = nil
                if self.refreshingID != nil, let provider {
                    self.error = "Couldn’t refresh \(provider.label). Check the CLI and try again."
                    return
                }
                self.error = provider == nil
                    ? "Couldn’t check installed CLIs. Refresh to try again."
                    : "Couldn’t confirm your changes. Refresh to check the saved settings."
                // A lost reply may follow a successful write. Never assume the
                // previous choice is still the destination for a new request.
                self.catalog = nil
                self.revision &+= 1
                return
            }
            if let row {
                if self.refreshingID != nil {
                    if !row.installed {
                        self.feedback = "\(row.label) wasn’t found on this Mac."
                    } else if let count = row.models?.count, count > 0 {
                        self.feedback = "\(row.label) is installed. \(count) \(count == 1 ? "model" : "models") listed."
                    } else {
                        self.feedback = "\(row.label) is installed. No model list available."
                    }
                } else if changes["select"] != nil {
                    self.feedback = "\(row.label) is now your default on this Mac."
                } else {
                    self.feedback = reset
                        ? "Saved \(row.label). Reasoning effort now follows the CLI default."
                        : "Saved settings for \(row.label) on this Mac."
                }
            }
            if self.catalog != next {
                self.catalog = next
                self.revision &+= 1
            }
        }
    }
}
