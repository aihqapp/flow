#if FLOW_COMPUTER_PLANS
import SwiftUI

struct PlannedAISettings: View {
    @ObservedObject var model: VoiceModel
    private final class Editor: ObservableObject {
        @Published var draft = ComputerAI()
        @Published var key = ""
        @Published var editing = false
        @Published var confirmDelete = false
        @Published var feedback = ""
    }
    @StateObject private var editor = Editor()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            DisclosureGroup("AI settings", isExpanded: $editor.editing) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("Flow tries local commands first. Choose a planner to help with other requests.")
                    Picker("When needed", selection: $editor.draft.planner) {
                        Text("Default CLI · " + (model.options.cli?.label ?? "Choose in General"))
                            .tag(TaskOptions.Planner.cli)
                        Text("API key").tag(TaskOptions.Planner.byok)
                        Text("Local model").tag(TaskOptions.Planner.local)
                        Text("Keep AI off").tag(TaskOptions.Planner.offline)
                    }
                    switch editor.draft.planner {
                    case .cli:
                        Text("Follows the AI provider in General. The CLI may send data to its service.")
                    case .byok:
                        apiFields
                    case .local:
                        TextField("Port/model, e.g. 1234/my-model", text: $editor.draft.localModel)
                            .accessibilityLabel("Local server port and model")
                        Text("Use a trusted OpenAI-compatible server on 127.0.0.1. The server may forward requests.")
                    case .offline:
                        Text("Only commands Flow can resolve on this Mac will run.")
                    }
                    if !editor.feedback.isEmpty { Text(editor.feedback).foregroundStyle(.primary) }
                    HStack {
                        Button("Cancel") { editor.editing = false }
                        Spacer()
                        Button(model.savingAI ? "Saving…" : "Save") { save() }
                            .buttonStyle(.borderedProminent)
                    }
                }.padding(.top, 6)
                    .font(.callout).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .disabled(model.savingAI)
            }
            .onChange(of: editor.editing) {
                editor.draft = model.computerAI
                editor.key = ""
                editor.feedback = ""
            }
            .onChange(of: editor.draft.planner) { editor.key = ""; editor.feedback = "" }
            .onChange(of: editor.draft.apiHost) { editor.key = ""; editor.feedback = "" }
            .onDisappear { editor.key = "" }

            if !editor.editing {
                Text(model.options.plannerLabel).font(.caption).foregroundStyle(.secondary)
                if model.canAllowTextPlanning, let target = model.target {
                    Toggle("Share text automatically for this app", isOn: Binding(
                        get: { model.automaticTextPlanning }, set: model.setAutomaticTextPlanning))
                    Text(verbatim: "When planning in " + target.name + ", Flow can send commands, including spoken words, and up to 120 control names, types and enabled states to " + model.options.reviewLabel + " for a plan and one revision. This ends when you change the target or provider or leave Computer Use. Images and browser tasks need separate consent.")
                        .font(.caption).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            if !editor.editing && model.ready && !model.options.browser {
                if model.options.supportsImages && model.options.validProvider {
                    Toggle("Offer a masked layout for this task", isOn: $model.options.vision)
                    if model.options.vision {
                        Text("After review, share one diagram of control positions. App pixels stay on this Mac.")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                Toggle("Allow switching apps after approval", isOn: $model.options.allowSwitch)
            }
        }
    }

    private var apiFields: some View {
        Group {
            TextField("Host, e.g. api.example.com", text: $editor.draft.apiHost)
                .accessibilityLabel("API hostname")
                .autocorrectionDisabled()
            TextField("Model ID", text: $editor.draft.apiModel).autocorrectionDisabled()
            SecureField("API key or leave blank to reuse", text: $editor.key)
            Text("Use a trusted HTTPS host with /v1/chat/completions and JSON schema support. Flow saves the key for this host in Keychain. Planning is text only.")
            if editor.draft.valid && editor.key.isEmpty {
                Button("Remove saved key…", role: .destructive) { editor.confirmDelete = true }
                    .confirmationDialog("Remove the key for " + editor.draft.apiHost + " from Keychain?",
                                        isPresented: $editor.confirmDelete, titleVisibility: .visible) {
                        Button("Remove key", role: .destructive) { save(delete: true) }
                        Button("Cancel", role: .cancel) {}
                    }
            }
        }
    }

    private func save(delete: Bool = false) {
        editor.feedback = ""
        model.saveComputerAI(editor.draft, key: editor.key, delete: delete) { error in
            if let error { editor.feedback = error }
            else { editor.editing = false }
        }
        editor.key = ""
    }
}
#endif
