import SwiftUI

struct WatchSheet: View {
    @ObservedObject var model: VoiceModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Window watches").font(.title2.weight(.semibold))
            if let app = model.target, model.mode == .computer, model.computerMode == .tasks,
               model.idle, model.ready {
                VStack(alignment: .leading, spacing: 10) {
                    Label("\(app.name)  ·  PID \(app.id)", systemImage: "macwindow").fontWeight(.medium)
                    Text("Watch for a phrase, or enter “changes” for any content change. Watches run locally without a model.")
                        .foregroundStyle(Color.muted).fixedSize(horizontal: false, vertical: true)
                    HStack {
                        TextField("Build complete", text: $model.watchText).textFieldStyle(.roundedBorder)
                            .accessibilityLabel("Watch condition")
                            .onSubmit(model.startWatch)
                        Button("Start watch", action: model.startWatch)
                            .buttonStyle(ActionStyle(main: true))
                            .disabled(!model.validCondition)
                    }
                    if !model.validCondition && !model.watchCondition.isEmpty {
                        Text("Use a shorter phrase.").foregroundStyle(.orange)
                    }
                }.padding(14).background(Color.rail, in: RoundedRectangle(cornerRadius: 12))
            }
            if model.watches.isEmpty {
                Text("You can continue working while Flow watches. Matches appear in the sidebar and on the Dock icon.")
                    .foregroundStyle(Color.muted).fixedSize(horizontal: false, vertical: true)
            } else {
                ScrollView {
                    LazyVStack(spacing: 12) {
                        ForEach(model.watches) { watch in
                            HStack(alignment: .top, spacing: 12) {
                                indicator(watch.state)
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(verbatim: watch.condition).fontWeight(.semibold).lineLimit(2)
                                    Text(verbatim: watch.app).font(.caption).foregroundStyle(Color.muted)
                                    Text(verbatim: watch.status).textSelection(.enabled)
                                }
                                Spacer()
                                if watch.state == .watching {
                                    Button("Stop") { model.stopWatch(watch.id) }
                                } else {
                                    Button("Remove") { model.removeWatch(watch.id) }
                                }
                            }
                            Divider()
                        }
                    }.padding(.trailing, 8)
                }.frame(height: 210)
            }
            HStack {
                if model.watches.contains(where: { $0.state != .watching }) {
                    Button("Clear finished", action: model.clearFinishedWatches)
                }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction)
            }.buttonStyle(ActionStyle())
        }.padding(24).frame(width: 470).background(Color.paper)
    }

    @ViewBuilder private func indicator(_ state: WindowWatch.State) -> some View {
        switch state {
        case .watching: Image(systemName: "eye").foregroundStyle(Color.violet).accessibilityLabel("Watching")
        case .matched: Image(systemName: "bell.badge.fill").foregroundStyle(.green).accessibilityLabel("Matched")
        case .stopped: Image(systemName: "stop.circle").foregroundStyle(Color.muted).accessibilityLabel("Stopped")
        case .failed: Image(systemName: "exclamationmark.circle").foregroundStyle(.orange).accessibilityLabel("Failed")
        }
    }
}

// One transparent drawing surface per display. It never receives focus or intercepts a click.
@MainActor
final class ControlBadges: ObservableObject {
    private var panels = [NSPanel]()

    func show(_ controls: [WindowControl]) {
        hide()
        guard let primary = NSScreen.screens.first else { return }
        for screen in NSScreen.screens {
            let view = NSView(frame: NSRect(origin: .zero, size: screen.frame.size))
            for control in controls {
                guard let bounds = control.bounds, bounds.width > 0, bounds.height > 0 else { continue }
                // CG uses the top left of the primary screen. AppKit uses its bottom left.
                let anchor = NSPoint(x: bounds.x, y: primary.frame.maxY - bounds.y)
                guard screen.frame.contains(anchor) else { continue }
                let label = NSTextField(labelWithString: String(control.ref.drop(while: { $0 == "c" })))
                label.font = .monospacedDigitSystemFont(ofSize: 12, weight: .bold)
                label.alignment = .center
                label.textColor = .white
                label.wantsLayer = true
                label.layer?.backgroundColor = NSColor(srgbRed: 0.33, green: 0.21, blue: 0.8, alpha: 1).cgColor
                label.layer?.borderColor = NSColor.white.cgColor
                label.layer?.borderWidth = 1.5
                label.layer?.cornerRadius = 9
                label.layer?.masksToBounds = true
                let width = max(22, label.intrinsicContentSize.width + 10)
                let x = min(max(0, anchor.x - screen.frame.minX - 6), screen.frame.width - width)
                let y = min(max(0, anchor.y - screen.frame.minY - 14), screen.frame.height - 20)
                label.frame = NSRect(x: x, y: y, width: width, height: 20)
                view.addSubview(label)
            }
            guard !view.subviews.isEmpty else { continue }
            let panel = NSPanel(contentRect: screen.frame, styleMask: [.borderless, .nonactivatingPanel],
                                backing: .buffered, defer: false)
            panel.level = .floating
            panel.isOpaque = false
            panel.backgroundColor = .clear
            panel.hasShadow = false
            panel.ignoresMouseEvents = true
            panel.hidesOnDeactivate = false
            panel.collectionBehavior = [.transient, .ignoresCycle, .fullScreenAuxiliary]
            panel.contentView = view
            panel.orderFrontRegardless()
            panels.append(panel)
        }
    }

    func hide() {
        for panel in panels { panel.orderOut(nil) }
        panels.removeAll()
    }
}
