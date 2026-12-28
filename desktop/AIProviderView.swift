import SwiftUI

// Rune polls this on the main thread to refresh its provider labels.
@_cdecl("flow_provider_revision")
@MainActor public func flowProviderRevision() -> UInt64 {
    AIProviderStore.shared.revision
}

@_cdecl("flow_provider_label")
@MainActor public func flowProviderLabel(_ bytes: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    let label = AIProviderStore.shared.currentLabel().utf8
    guard capacity > 0 else { return 0 }
    bytes[0] = 0
    guard label.count < capacity else { return 0 }
    for (index, byte) in label.enumerated() { bytes[index] = byte }
    bytes[label.count] = 0
    return label.count
}

@_cdecl("flow_ai_provider")
@MainActor public func flowAIProvider() {
    guard let parent = NSApp.keyWindow ?? NSApp.mainWindow, parent.attachedSheet == nil else { return }
    let sheet = NSWindow(contentRect: NSRect(origin: .zero, size: AIProviderView.size),
                         styleMask: [.titled], backing: .buffered, defer: false)
    sheet.isReleasedWhenClosed = false
    sheet.appearance = parent.appearance
    sheet.title = "AI provider"
    let host = NSHostingView(rootView: AIProviderView(store: .shared) { [weak sheet] in
        if let sheet { sheet.sheetParent?.endSheet(sheet) }
    })
    host.sizingOptions = [.preferredContentSize, .minSize, .maxSize]
    sheet.contentView = host
    parent.beginSheet(sheet) { _ in sheet.contentView = nil }
}

struct AIProviderView: View {
    static let size = NSSize(width: 618, height: 456)
    @ObservedObject var store: AIProviderStore
    let close: () -> Void
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text("Default AI provider").font(.title2.bold())
                    Spacer()
                    Circle().fill(Color(nsColor: .systemGreen)).frame(width: 8, height: 8)
                        .accessibilityHidden(true)
                    Text("Installed").font(.callout).foregroundStyle(.secondary)
                }
                Text("Choose a CLI for Ask, Transforms and Computer Use on this Mac.")
                    .foregroundStyle(.secondary)
            }
            if let catalog = store.catalog {
                ScrollView {
                    VStack(spacing: 6) {
                        ForEach(catalog.choices) { provider in
                            ProviderRow(store: store, provider: provider,
                                        selected: provider.id == catalog.selected?.id)
                        }
                    }.padding(10)
                }
                .background(scheme == .dark ? Color.black.opacity(0.24) :
                                Color(red: 0.957, green: 0.945, blue: 0.929),
                            in: RoundedRectangle(cornerRadius: 14))
            } else {
                VStack(spacing: 10) {
                    if store.busy {
                        ProgressView("Checking installed CLIs…")
                    } else {
                        Button("Refresh") { store.refresh() }
                    }
                }.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            HStack(spacing: 20) {
                Group {
                    if let error = store.error {
                        Label(error, systemImage: "exclamationmark.triangle")
                    } else if let message = store.feedback {
                        Text(message)
                    } else if let catalog = store.catalog, catalog.selected?.selectable != true {
                        Text("Choose an installed CLI or refresh after installation.")
                    } else {
                        Text("Saved chats keep their original CLI. Images require Codex. Enable CLI rewrites and meeting notes in Labs.")
                    }
                }.font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("provider-feedback")
                Spacer(minLength: 0)
                Button("Done", action: close).keyboardShortcut(.cancelAction)
                    .buttonStyle(.borderedProminent).disabled(store.busy)
            }.frame(minHeight: 36)
        }.padding(20).frame(width: Self.size.width, height: Self.size.height)
            .onAppear { store.refresh() }
    }
}

private struct ProviderRow: View {
    @ObservedObject var store: AIProviderStore
    let provider: AIProvider
    let selected: Bool
    @Environment(\.colorScheme) private var scheme
    private final class Draft: ObservableObject {
        @Published var showDetails = false
        @Published var editing = false
        @Published var custom = ""
    }
    @StateObject private var draft = Draft()

    private var status: String {
        if !provider.installed { return "Not installed" }
        return provider.selectable ? "Installed" : "Unavailable"
    }

    private var card: Color {
        scheme == .dark ? Color(white: 0.185) : .white
    }

    private var identity: some View {
        Button { store.select(provider) } label: {
            HStack(spacing: 8) {
                Circle().strokeBorder(.secondary, lineWidth: 1)
                    .overlay {
                        if selected {
                            Circle().fill(.primary)
                            Image(systemName: "checkmark").font(.system(size: 10, weight: .bold))
                                .foregroundStyle(card)
                        }
                    }.frame(width: 18, height: 18)
                Circle().fill(provider.selectable ? Color(nsColor: .systemGreen) : Color.secondary)
                    .frame(width: 8, height: 8)
                Text(provider.label).font(.system(size: 14, weight: .semibold)).lineLimit(1)
            }.frame(height: 30).contentShape(Rectangle())
        }.buttonStyle(.plain)
            .disabled(store.busy || !provider.selectable)
            .help(provider.path ?? status)
            .accessibilityIdentifier("provider-" + provider.id)
            .accessibilityLabel(provider.label)
            .accessibilityValue((selected ? "Default, " : "") + status)
            .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var details: some View {
        Button { draft.showDetails = true } label: {
            Image(systemName: "info.circle").font(.system(size: 13, weight: .medium))
                .frame(width: 24, height: 28).contentShape(Rectangle())
        }.buttonStyle(.plain).foregroundStyle(.secondary)
            .accessibilityLabel("About \(provider.label)")
            .help("About \(provider.label)")
            .popover(isPresented: $draft.showDetails) {
                VStack(alignment: .leading, spacing: 8) {
                    Text(provider.label).font(.headline)
                    if provider.installed {
                        Text("Sign in through the CLI. Ask uses \(provider.label)’s permissions to run commands and edit files.")
                        if let path = provider.path {
                            Text(path).font(.caption.monospaced()).foregroundStyle(.secondary)
                                .textSelection(.enabled)
                        }
                        if !provider.supportsThreads {
                            Text("Select “Save chat on this Mac” in Ask to include recent messages with follow-ups.")
                        }
                        switch provider.id {
                        case "claude": Text("Available Claude models depend on your plan.")
                        case "agy": Text("Antigravity may save conversations.")
                        case "kimi": Text("Review requests for extra permissions in Kimi Code. Transforms require ACP plan mode.")
                        default: EmptyView()
                        }
                        if provider.efforts?.isEmpty == false {
                            Text("Choose CLI default to follow the model or reasoning effort set in the CLI.")
                        }
                    } else {
                        Text("Install \(provider.label), then refresh this row to check again.")
                    }
                }.frame(width: 258, alignment: .leading).fixedSize(horizontal: false, vertical: true)
                    .padding(16)
            }
    }

    private var refresh: some View {
        Button { store.refresh(provider) } label: {
            Group {
                if store.refreshingID == provider.id {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: "arrow.clockwise").font(.system(size: 14, weight: .medium))
                }
            }.frame(width: 28, height: 30).contentShape(Rectangle())
        }.buttonStyle(.plain).foregroundStyle(.secondary)
            .disabled(store.busy)
            .accessibilityLabel("Refresh \(provider.label)")
            .accessibilityIdentifier("refresh-" + provider.id)
            .help(["kiro-cli", "opencode", "agy"].contains(provider.id)
                ? "Ask \(provider.label) for available models. This may contact the provider."
                : "Check \(provider.label) and reload local model settings")
    }

    private func optionMenu(_ title: String, key: String, value: String, label: String,
                            inherited: String?, choices: [String], names: [String: String] = [:],
                            custom: Bool = false, onSelect: @escaping (String) -> Void) -> some View {
        let fallback = inherited.flatMap { $0.isEmpty ? nil : "CLI default (\($0))" } ?? "CLI default"
        let options = choices.contains(value) || value.isEmpty ? choices : choices + [value]
        let spoken = value.isEmpty ? fallback : label
        return Menu {
            Picker(title, selection: Binding(get: { value }, set: onSelect)) {
                Text(fallback).tag("")
                ForEach(options, id: \.self) { id in
                    Text(names[id] ?? id).tag(id)
                }
            }.pickerStyle(.inline)
            if custom {
                Divider()
                Button("Custom…") {
                    draft.custom = value
                    draft.editing = true
                }
            }
        } label: {
            HStack(spacing: 4) {
                Text(label).font(.system(size: 14)).lineLimit(1).truncationMode(.middle)
                Spacer(minLength: 0)
                Image(systemName: "chevron.up.chevron.down").font(.system(size: 10, weight: .semibold))
            }.padding(.horizontal, 8).frame(height: 30)
                .background(scheme == .dark ? Color.black.opacity(0.16) :
                                Color(red: 0.992, green: 0.981, blue: 0.967),
                            in: RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(
                    scheme == .dark ? Color(white: 0.56) : Color(red: 0.52, green: 0.50, blue: 0.48),
                    lineWidth: 1))
                .contentShape(Rectangle())
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).disabled(store.busy)
        .accessibilityIdentifier(key + "-" + provider.id)
        .accessibilityLabel(provider.label + " " + title).accessibilityValue(spoken)
        .help("\(provider.label) \(title) · \(spoken)")
    }

    private var editor: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Custom model for \(provider.label)").font(.headline)
            TextField(provider.id == "opencode" ? "provider/model" : "Model ID", text: $draft.custom)
            if !draft.custom.isEmpty && !provider.validModelID(draft.custom) {
                Text(provider.id == "opencode" ? "Use provider/model or provider/model#variant." :
                     "Use a model ID of up to 120 characters, starting with a letter or number.")
                    .foregroundStyle(.secondary).font(.callout)
            }
            HStack {
                Spacer()
                Button("Cancel") { draft.editing = false }.keyboardShortcut(.cancelAction)
                Button("Save") {
                    store.configure(provider, model: draft.custom, effort: provider.effort ?? "")
                    draft.editing = false
                }.keyboardShortcut(.defaultAction).disabled(!provider.validModelID(draft.custom) || store.busy)
            }
        }.padding(16).frame(width: 300)
    }

    var body: some View {
        HStack(spacing: 6) {
            HStack(spacing: 2) {
                identity
                details
                Spacer(minLength: 0)
            }
            HStack(spacing: 6) {
                if !provider.selectable {
                    Text(status).foregroundStyle(.secondary)
                } else if provider.optionsInvalid == true {
                    Text("Invalid settings").foregroundStyle(.secondary)
                    Button("Reset to CLI default") { store.configure(provider, model: "", effort: "") }
                        .disabled(store.busy)
                } else {
                    if provider.customModel == true || provider.models?.isEmpty == false {
                        optionMenu("model", key: "model", value: provider.model ?? "", label: provider.modelName,
                                   inherited: provider.defaultModel, choices: provider.models ?? [],
                                   names: provider.modelLabels ?? [:], custom: provider.customModel == true) { next in
                            store.configure(provider, model: next, effort: provider.effort ?? "")
                        }.popover(isPresented: $draft.editing) { editor }
                    } else {
                        Text(provider.modelName).foregroundStyle(.secondary)
                    }
                    if let efforts = provider.efforts, !efforts.isEmpty {
                        optionMenu("reasoning effort", key: "effort", value: provider.effort ?? "",
                                   label: provider.effortName.isEmpty ? "Default effort" : provider.effortName,
                                   inherited: provider.defaultEffort, choices: efforts) { next in
                            store.configure(provider, model: provider.model ?? "", effort: next)
                        }.frame(width: 128)
                    }
                }
            }.frame(width: 300, alignment: .leading)
            refresh
        }
        .padding(.leading, 12).padding(.trailing, 8).frame(height: 44)
        .background(card, in: RoundedRectangle(cornerRadius: 12))
        .overlay(RoundedRectangle(cornerRadius: 12)
            .strokeBorder(selected ? Color.primary : Color.primary.opacity(0.1), lineWidth: selected ? 2 : 1))
    }
}
