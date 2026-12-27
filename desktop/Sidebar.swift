import SwiftUI

struct Sidebar: View {
    @ObservedObject var model: VoiceModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 10) {
                FlowMark()
                Text("Flow").font(.system(size: 23, weight: .bold, design: .rounded))
            }.padding(.leading, 9).padding(.top, 42).padding(.bottom, 14)
            if let returnToMain = FlowWorkspace.shared.returnToMain {
                row("Dictation & settings", icon: "waveform", selected: false, perform: returnToMain)
                    .padding(.bottom, 4)
            }
            Group {
                ForEach(Mode.allCases, id: \.self) { mode in
                    row(mode.rawValue, icon: mode.symbol, selected: model.mode == mode) {
                        model.selectMode(mode)
                    }.padding(.bottom, 4)
                }
                Rectangle().fill(Color.hairline).frame(height: 1)
                    .padding(.vertical, 18).padding(.horizontal, 9)
                if model.mode == .ask {
                    HStack {
                        Text("CONVERSATIONS").font(.system(size: 10.5, weight: .semibold)).tracking(0.8)
                        Spacer()
                        if let project = model.project {
                            Button { model.selectProject(project) } label: {
                                Image(systemName: "arrow.clockwise").font(.system(size: 13))
                            }.buttonStyle(.plain).help("Refresh conversations").accessibilityLabel("Refresh conversations")
                        }
                        Button { model.openChat(nil) } label: {
                            Image(systemName: "square.and.pencil").font(.system(size: 15))
                        }.buttonStyle(.plain).help("New conversation").accessibilityLabel("New conversation")
                        .keyboardShortcut("n").disabled(model.project == nil)
                    }.foregroundStyle(Color.muted).padding(.horizontal, 10).padding(.bottom, 13)
                    if model.names.isEmpty {
                        Text(model.project == nil ? "Select a project to see its conversations." : "Your first conversation will appear here.")
                            .font(.system(size: 13)).lineSpacing(3).foregroundStyle(Color.muted)
                            .padding(.horizontal, 10).fixedSize(horizontal: false, vertical: true)
                    } else {
                        ScrollView {
                            LazyVStack(spacing: 3) {
                                ForEach(model.names, id: \.self) { name in
                                    row(model.title(name), icon: "bubble.left",
                                        selected: name == model.conversation, compact: true) {
                                        model.openChat(name)
                                    }.help(name)
                                }
                            }
                        }
                    }
                } else {
                    row("Task history", icon: "clock.arrow.circlepath", selected: false) {
                        model.showTaskHistory = true
                    }.help("Search tasks and configure local storage")
                    Text("Mac window actions").font(.caption).foregroundStyle(Color.muted)
                    HStack(spacing: 16) {
                        Button { model.undoLast(redo: false) } label: {
                            Label("Undo last", systemImage: "arrow.uturn.backward")
                        }.help("Review the last reversible native action. Browser undo stays in its session.")
                        Button { model.undoLast(redo: true) } label: {
                            Label("Redo", systemImage: "arrow.uturn.forward")
                        }
                    }.buttonStyle(.plain).font(.system(size: 13, weight: .medium)).foregroundStyle(Color.violet)
                        .padding(.vertical, 13).disabled(model.controller == nil)
                    Text("HOW TO TRY IT").font(.system(size: 10.5, weight: .semibold)).tracking(0.8)
                        .foregroundStyle(Color.muted).padding(.horizontal, 10).padding(.bottom, 14)
                    ForEach(steps.indices, id: \.self) { i in
                        HStack(alignment: .top, spacing: 9) {
                            Text("\(i + 1)").font(.system(size: 11, weight: .semibold))
                                .frame(width: 18, height: 18).background(Color.wash, in: Circle()).foregroundStyle(Color.violet)
                            Text(steps[i]).font(.system(size: 13)).fixedSize(horizontal: false, vertical: true)
                        }.padding(.horizontal, 8).padding(.bottom, 13)
                    }
                }
            }.disabled(!model.idle || model.connecting || model.loading)
            Spacer(minLength: 14)
            if !model.watches.isEmpty {
                Button { model.showWatches = true } label: {
                    HStack {
                        Label("Watches", systemImage: model.matchedCount > 0 ? "bell.badge.fill" : "bell")
                        Spacer()
                        Text(model.matchedCount > 0 ? "\(model.matchedCount) found" : "\(model.watches.count)")
                            .font(.caption.weight(.medium))
                    }.foregroundStyle(Color.violet).padding(10)
                        .background(Color.wash, in: RoundedRectangle(cornerRadius: 10))
                }.buttonStyle(.plain).padding(.bottom, 12)
            }
            HStack(spacing: 10) {
                Circle().fill(model.hexVersion == nil ? Color.orange : .green).frame(width: 8, height: 8)
                VStack(alignment: .leading, spacing: 3) {
                    Text(model.hexVersion == nil ? (model.checking ? "Checking voice" : "Voice unavailable") : "Voice ready")
                        .font(.system(size: 13, weight: .medium))
                    Text(model.hexVersion.map { "Engine " + $0 } ?? "Check dictation settings")
                        .font(.system(size: 11.5)).foregroundStyle(Color.muted)
                }
                Spacer()
                Button(action: model.checkHex) { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.plain).foregroundStyle(Color.muted).disabled(model.checking)
                    .help("Check voice again").accessibilityLabel("Check voice again")
            }.padding(.horizontal, 10).padding(.bottom, 23)
        }.padding(.horizontal, 14).frame(maxHeight: .infinity).background(Color.rail)
    }

    private var steps: [String] {
        if model.options.browser { return ["Open a temporary browser session.", "Review a command or use the browser examples.", "Use Undo last before Finish. Browser undo ends with the session."] }
        return model.computerMode == .tasks
            ? ["Choose one app or open Flow Practice.", "Record a command or pick an example.", "Review the app and planner.", "Approve one step at a time. Pause to change the plan."]
            : ["Open Flow Practice.", "Say “Click Blue, then click Green.”", "Review each press."]
    }

    private func row(_ title: String, icon: String, selected: Bool, compact: Bool = false,
                     perform: @escaping () -> Void) -> some View {
        Button(action: perform) {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.system(size: compact ? 13 : 16)).frame(width: 19)
                Text(title).lineLimit(1).truncationMode(.middle)
                    .font(.system(size: compact ? 12.5 : 14, weight: selected ? .semibold : .medium))
                Spacer(minLength: 0)
            }.padding(.horizontal, 10).frame(height: compact ? 34 : 40)
                .foregroundStyle(selected ? Color.violet : Color.ink)
                .background(selected ? Color.wash : .clear, in: RoundedRectangle(cornerRadius: 10))
                .contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityAddTraits(selected ? .isSelected : [])
    }
}
