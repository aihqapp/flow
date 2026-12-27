import SwiftUI

struct HistoryTask: Decodable, Identifiable {
    let id, kind, status: String
    let goal: String?
    let started, updated: Double

    var title: String {
        switch kind {
        case "start": return "Flow Tasks"
        case "computer": return "Buttons"
        case "watch": return "Watch"
        default: return kind.capitalized
        }
    }
    var date: Date { Date(timeIntervalSince1970: started / 1000) }
    var draft: String? { kind == "undo" || status == "running" ? nil : goal }
}

struct HistoryEntry: Decodable {
    let kind, text: String
    let at: Double
    var date: Date { Date(timeIntervalSince1970: at / 1000) }
}

@MainActor
final class TaskHistoryModel: ObservableObject {
    struct Settings: Decodable {
        let enabled, rememberUndo: Bool
        let days: Int
    }

    private struct Page: Decodable {
        let settings: Settings
        let tasks: [HistoryTask]?
        let before: String?
        let task: HistoryTask?
        let timeline: [HistoryEntry]?
        let offset: Int?
    }

    @Published private(set) var settings = Settings(enabled: false, rememberUndo: false, days: 30)
    @Published private(set) var tasks = [HistoryTask]()
    @Published private(set) var selected: HistoryTask?
    @Published private(set) var timeline = [HistoryEntry]()
    @Published private(set) var busy = false
    @Published private(set) var error: String?
    @Published private(set) var before: String?
    @Published private(set) var offset: Int?
    @Published var search = ""
    @Published var confirm = false

    private let bridge: Bridge
    private var lastSearch = ""

    init(executable: URL) { bridge = Bridge(executable: executable) }

    func list(more: Bool = false) {
        var query: [String: Any] = ["action": "list", "search": search]
        if more, let before, lastSearch == search { query["before"] = before }
        request(query)
    }

    func configure(enabled: Bool? = nil, days: Int? = nil, rememberUndo: Bool? = nil) {
        request(["action": "configure", "enabled": enabled ?? settings.enabled,
                 "days": days ?? settings.days, "remember_undo": rememberUndo ?? settings.rememberUndo])
    }

    func detail(_ id: String, more: Bool = false) {
        request(["action": "detail", "id": id, "offset": more ? offset ?? 0 : 0])
    }

    func delete(_ id: String) { request(["action": "delete", "id": id]) }
    func clear() { request(["action": "clear"]) }

    private func request(_ query: [String: Any]) {
        guard !busy else { return }
        busy = true
        error = nil
        bridge.start(["op": "tasks", "query": query]) { [weak self] response in
            guard let self else { return }
            self.busy = false
            let decoder = JSONDecoder()
            decoder.keyDecodingStrategy = .convertFromSnakeCase
            guard response.event == .result, let text = response.text,
                  let page = try? decoder.decode(Page.self, from: Data(text.utf8)) else {
                self.error = response.event == .error ? response.text : "Invalid task history response."
                return
            }
            self.settings = page.settings
            if let tasks = page.tasks {
                self.lastSearch = query["search"] as? String ?? ""
                self.search = self.lastSearch
                self.tasks = query["before"] == nil ? tasks : self.tasks + tasks
                self.before = page.before
                self.selected = nil
                self.timeline = []
                self.offset = nil
            } else if let task = page.task, let entries = page.timeline {
                self.timeline = query["offset"] as? Int == 0 ? entries : self.timeline + entries
                self.selected = task
                self.offset = page.offset
            }
        }
    }
}

struct TaskHistoryView: View {
    @StateObject private var model: TaskHistoryModel
    @Environment(\.dismiss) private var dismiss
    private let replay: (String, String) -> Void

    @MainActor
    init(executable: URL, replay: @escaping (String, String) -> Void) {
        _model = StateObject(wrappedValue: TaskHistoryModel(executable: executable))
        self.replay = replay
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                if model.selected != nil {
                    Button { model.list() } label: { Label("All tasks", systemImage: "chevron.left") }
                }
                Text("Task history").font(.title2.bold())
                Spacer()
                if model.busy { ProgressView().controlSize(.small) }
                Button {
                    if let selected = model.selected { model.detail(selected.id) }
                    else { model.list() }
                } label: { Label("Refresh", systemImage: "arrow.clockwise").labelStyle(.iconOnly) }
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }
            if let error = model.error { Text(error).foregroundStyle(.red) }
            if let task = model.selected { detail(task) } else { catalog }
        }
        .disabled(model.busy)
        .padding(20)
        .frame(width: 600, height: 540)
        .onAppear { model.list() }
        .alert(model.selected == nil ? "Clear all task history?" : "Delete this task?", isPresented: $model.confirm) {
            Button("Cancel", role: .cancel) {}
            Button("Delete", role: .destructive) {
                if let task = model.selected { model.delete(task.id) } else { model.clear() }
            }
        } message: {
            Text("This also removes associated saved undo data. Actions already taken stay in effect.")
        }
    }

    @ViewBuilder private var catalog: some View {
        HStack {
            Toggle("Save tasks on this Mac", isOn: Binding(get: { model.settings.enabled }, set: {
                model.configure(enabled: $0)
            }))
            Spacer()
            Picker("Keep for", selection: Binding(get: { model.settings.days }, set: {
                model.configure(days: $0)
            })) {
                ForEach([7, 30, 90], id: \.self) { Text("\($0) days").tag($0) }
            }.fixedSize()
        }
        Text("Stores up to 1,000 tasks with goals, decisions and outcomes. Some goals are hidden for privacy. Turning this off keeps past tasks until they expire.")
            .font(.callout).foregroundStyle(.secondary)
        if model.settings.enabled {
            Toggle("Remember undo across restarts", isOn: Binding(get: { model.settings.rememberUndo }, set: {
                model.configure(rememberUndo: $0)
            }))
            Text("Stores reversible field values and window details privately on this Mac. Deleting a task also removes its undo records. Turning off either option clears saved undo.")
                .font(.callout).foregroundStyle(.secondary)
        }
        HStack {
            TextField("Search goals, types or status", text: $model.search).onSubmit { model.list() }
            Button("Search") { model.list() }
            Button("Clear all…", role: .destructive) { model.confirm = true }
        }
        List {
            if model.tasks.isEmpty {
                Text("No matching tasks").foregroundStyle(.secondary)
            }
            ForEach(model.tasks) { task in
                Button { model.detail(task.id) } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(task.goal ?? task.title).lineLimit(2)
                            Text("\(task.title) · \(task.date.formatted())").foregroundStyle(.secondary).font(.caption)
                        }
                        Spacer()
                        Text(task.status.capitalized).foregroundStyle(.secondary)
                        Image(systemName: "chevron.right")
                    }.padding(.vertical, 4).contentShape(Rectangle())
                }.buttonStyle(.plain)
            }
            if model.before != nil { Button("More tasks") { model.list(more: true) } }
        }
    }

    @ViewBuilder private func detail(_ task: HistoryTask) -> some View {
        Text("\(task.title) · \(task.status.capitalized) · \(task.date.formatted())").foregroundStyle(.secondary)
        if let goal = task.goal {
            ScrollView { Text(goal).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }
                .frame(maxHeight: 90)
        } else { Text("Goal withheld for privacy") }
        List {
            ForEach(model.timeline.indices, id: \.self) { index in
                let entry = model.timeline[index]
                HStack(alignment: .top) {
                    Text(entry.date.formatted(date: .omitted, time: .standard)).monospacedDigit().foregroundStyle(.secondary)
                    Text(entry.text).textSelection(.enabled)
                }.padding(.vertical, 3)
            }
            if model.offset != nil { Button("More events") { model.detail(task.id, more: true) } }
        }
        HStack {
            Button("Delete…", role: .destructive) { model.confirm = true }.disabled(task.status == "running")
            Spacer()
            if let draft = task.draft {
                Button("Use goal as draft") {
                    dismiss()
                    replay(draft, task.kind)
                }
            }
        }
    }
}
