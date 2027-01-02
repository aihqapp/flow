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

    func show(_ controls: [WindowControl], outline: Bool = false) {
        hide()
        guard let primary = NSScreen.screens.first else { return }
        for screen in NSScreen.screens {
            let view = NSView(frame: NSRect(origin: .zero, size: screen.frame.size))
            for control in controls {
                guard let bounds = control.bounds, bounds.width > 0, bounds.height > 0 else { continue }
                // CG uses the top left of the primary screen. AppKit uses its bottom left.
                let anchor = NSPoint(x: bounds.x, y: primary.frame.maxY - bounds.y)
                if outline {
                    let frame = NSRect(x: anchor.x - screen.frame.minX, y: anchor.y - screen.frame.minY - bounds.height,
                                       width: bounds.width, height: bounds.height)
                    guard view.bounds.intersects(frame) else { continue }
                    let border = NSView(frame: frame.insetBy(dx: -3, dy: -3))
                    border.wantsLayer = true
                    border.layer?.borderColor = NSColor.systemPurple.cgColor
                    border.layer?.borderWidth = 3
                    border.layer?.cornerRadius = 5
                    view.addSubview(border)
                    continue
                }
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

/// A result mark is output only. Geometry comes from the final verified
/// observation, never from a proposal or the planner's viewport coordinates.
@MainActor
final class ResultMark {
    weak var sessionPanel: NSPanel?
    private var panel: NSPanel?
    private(set) var lastElement: AXUIElement?
    private var expiry: Task<Void, Never>?
    private var revision = UUID()
    var visible: Bool { panel?.isVisible == true }
    var visiblePanel: NSPanel? { visible ? panel : nil }

    private static func rectangle(_ box: WindowControl.Bounds) -> CGRect? {
        guard [box.x, box.y, box.width, box.height].allSatisfy({ $0.isFinite && abs($0) < 100_000 }),
              box.width > 0, box.height > 0 else { return nil }
        return CGRect(x: box.x, y: box.y, width: box.width, height: box.height)
    }

    static func visibleTarget(_ mark: TaskGuidance, frontPID: Int32?, launched: UInt64?,
                              windows: [[String: Any]], ignoring overlay: Int?,
                              checkSystemSurfaces: Bool = false) -> CGRect? {
        guard mark.pid > 0, mark.pid == frontPID, mark.launched > 0, mark.launched == launched,
              mark.window_id > 0, let expected = rectangle(mark.window_bounds),
              let target = rectangle(mark.bounds), expected.contains(target) else { return nil }
        // CG returns front to back. Never look through another app or
        // our session pill. Some system surfaces span a whole display
        // even where the original app is still the hit target.
        for row in windows {
            guard let id = row[kCGWindowNumber as String] as? UInt32,
                  let owner = row[kCGWindowOwnerPID as String] as? Int32,
                  let layer = row[kCGWindowLayer as String] as? Int,
                  let box = row[kCGWindowBounds as String] as? [String: Any],
                  let frame = CGRect(dictionaryRepresentation: box as CFDictionary) else { return nil }
            if owner == getpid() && Int(id) == overlay { continue }
            if let alpha = row[kCGWindowAlpha as String] as? Double, alpha == 0 { continue }
            if id == mark.window_id {
                guard owner == mark.pid, layer == 0, frame == expected else { return nil }
                return target
            }
            if owner == mark.pid && layer == 0 { return nil }
            guard frame.intersects(target) else { continue }
            guard checkSystemSurfaces, owner != mark.pid, owner != getpid(),
                  layer >= Int(CGWindowLevelForKey(.dockWindow)),
                  layer <= Int(CGWindowLevelForKey(.statusWindow)) + 1,
                  let service = NSRunningApplication(processIdentifier: owner),
                  service.activationPolicy == .accessory,
                  service.executableURL?.resolvingSymlinksInPath().path.hasPrefix("/System/Library/") == true,
                  let primary = NSScreen.screens.first,
                  NSScreen.screens.contains(where: { screen in
                      var rect = screen.frame
                      rect.origin.y = primary.frame.maxY - rect.maxY
                      return rect == frame
                  }) else { return nil }
        }
        return nil
    }

    // Presentation only. A hit must independently recover the same
    // named element in the front app. Never translate the mark to input.
    // The AX reference is retained for CFEqual only. All AX messages run
    // away from the UI thread and never hold up interrupt or Stop handling.
    private final class Hit: @unchecked Sendable {
        let element: AXUIElement
        init(_ element: AXUIElement) { self.element = element }
    }

    nonisolated private static func hit(_ mark: TaskGuidance, target: CGRect) -> Hit? {
        guard AXIsProcessTrusted() else { return nil }
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.05)
        var item: AXUIElement?
        guard AXUIElementCopyElementAtPosition(system, Float(target.midX), Float(target.midY), &item) == .success,
              let item else { return nil }
        AXUIElementSetMessagingTimeout(item, 0.05)
        var pid: pid_t = 0
        func attribute(_ key: String) -> CFTypeRef? {
            var value: CFTypeRef?
            guard AXUIElementCopyAttributeValue(item, key as CFString, &value) == .success else { return nil }
            return value
        }
        var frame = CGRect.zero
        guard AXUIElementGetPid(item, &pid) == .success, pid == mark.pid,
              let position = attribute("AXPosition"), CFGetTypeID(position) == AXValueGetTypeID(),
              let size = attribute("AXSize"), CFGetTypeID(size) == AXValueGetTypeID(),
              AXValueGetValue(position as! AXValue, .cgPoint, &frame.origin),
              AXValueGetValue(size as! AXValue, .cgSize, &frame.size), target == frame else { return nil }
        var keys = ["AXTitle", "AXDescription", "AXPlaceholderValue"]
        if attribute("AXRole") as? String == "AXStaticText" { keys.append("AXValue") }
        let match = keys.contains { key in
            (attribute(key) as? String)?.caseInsensitiveCompare(mark.label) == .orderedSame
        }
        return match ? Hit(item) : nil
    }

    private func checkedHit(_ mark: TaskGuidance, at frame: CGRect, revision: UUID) async -> Hit? {
        let start = ContinuousClock.now
        let item = await Task.detached(priority: .userInitiated) { Self.hit(mark, target: frame) }.value
        guard !Task.isCancelled, self.revision == revision, start.duration(to: .now) <= .milliseconds(100),
              current(mark) == frame else { return nil }
        return item
    }

    func confirms(_ mark: TaskGuidance, element: AXUIElement) async -> Bool {
        guard visible, let rect = current(mark),
              let checked = await checkedHit(mark, at: rect, revision: revision),
              visible, let lastElement else { return false }
        return CFEqual(checked.element, element) && CFEqual(lastElement, element)
    }

    func trackedElement(_ mark: TaskGuidance, at target: CGRect) async -> AXUIElement? {
        await checkedHit(mark, at: target, revision: revision)?.element
    }

    // Keep the original display and geometry throughout the animation.
    @MainActor struct Placement {
        let screen: NSScreen
        let primary: NSScreen
        let room: CGRect
        let target: CGRect
        private let top: CGFloat

        init?(_ anchor: CGRect) {
            guard let main = NSScreen.screens.first else { return nil }
            let box = CGRect(x: anchor.minX, y: main.frame.maxY - anchor.maxY,
                             width: anchor.width, height: anchor.height)
            guard let display = NSScreen.screens.first(where: { $0.visibleFrame.contains(box) }) else { return nil }
            primary = main
            top = main.frame.maxY
            screen = display
            room = display.visibleFrame
            target = box
        }

        var current: Bool {
            primary === NSScreen.screens.first && primary.frame.maxY == top &&
                NSScreen.screens.contains(where: { $0 === screen }) && screen.visibleFrame == room
        }
    }

    func current(_ mark: TaskGuidance) -> CGRect? {
        guard let app = NSWorkspace.shared.frontmostApplication, app.processIdentifier == mark.pid,
              let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                       kCGNullWindowID) as? [[String: Any]] else { return nil }
        // Mirror launchDate and the kernel fallback used by the controller.
        let launched: UInt64
        if let date = app.launchDate {
            let micros = date.timeIntervalSince1970 * 1_000_000
            guard micros > 0, micros < Double(UInt64.max) else { return nil }
            launched = UInt64(micros)
        } else {
            var info = proc_bsdinfo()
            let size = Int32(MemoryLayout<proc_bsdinfo>.size)
            guard proc_pidinfo(mark.pid, PROC_PIDTBSDINFO, 0, &info, size) == size,
                  info.pbi_pid == UInt32(mark.pid), info.pbi_start_tvusec < 1_000_000 else { return nil }
            launched = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec
        }
        return Self.visibleTarget(mark, frontPID: app.processIdentifier, launched: launched,
                                  windows: windows, ignoring: panel?.windowNumber, checkSystemSurfaces: true)
    }

    private static func inputCounts() -> [UInt32] {
        // Notice takeovers without installing a tap or receiving keystrokes.
        [CGEventType.leftMouseDown, .rightMouseDown, .otherMouseDown, .scrollWheel, .keyDown].map {
            CGEventSource.counterForEventType(.combinedSessionState, eventType: $0)
        }
    }

    static func placement(for target: CGRect, in room: CGRect, avoiding panel: CGRect?) -> CGRect? {
        let size = CGSize(width: 238, height: 88)
        let y = min(max(target.midY - 22, room.minY), room.maxY - size.height)
        let left = target.minX - 3 - size.width
        let right = target.maxX + 3
        for x in target.midX > room.midX ? [left, right] : [right, left] {
            let rect = CGRect(origin: CGPoint(x: x, y: y), size: size)
            if room.contains(rect), panel?.intersects(rect) != true { return rect }
        }
        return nil
    }

    func show(_ mark: TaskGuidance, exporting: Bool = false) async {
        hide()
        let token = revision
        let stamp = Self.inputCounts()
        guard let anchor = current(mark) else { return }
        var hit = await checkedHit(mark, at: anchor, revision: token)
        // A just-updated toolbar may not be hit-testable on the first
        // frame. Repeat only the read, with the original identity and
        // input fence. Never issue or retry an action from this view.
        if hit == nil, !Task.isCancelled, revision == token {
            do { try await Task.sleep(for: .milliseconds(32)) } catch { return }
            guard revision == token, Self.inputCounts() == stamp, current(mark) == anchor else { return }
            hit = await checkedHit(mark, at: anchor, revision: token)
        }
        guard let original = hit, let placement = Placement(anchor) else { return }
        let target = placement.target, room = placement.room
        guard let rect = Self.placement(for: target, in: room, avoiding: sessionPanel?.frame) else { return }
        let drawing = ActionCursor.surface(rect)
        if exporting {
            // The media encoder expects the original arrow-only crop.
            let arrow = ResultArrow(frame: NSRect(origin: .zero, size: rect.size))
            arrow.label = mark.label
            arrow.fromLeft = rect.maxX < target.minX
            arrow.tip = target.midY - rect.minY
            drawing.contentView = arrow
        } else {
            drawing.contentView = CursorArt(frame: rect, target: target, label: mark.label)
        }
        panel = drawing
        guard current(mark) == anchor, Self.inputCounts() == stamp else { return hide() }
        drawing.orderFrontRegardless()
        if drawing.isVisible {
            lastElement = original.element
            (drawing.contentView as? CursorArt)?.animate()
        }
        expiry = Task { [weak self] in
            // Encoding may outlive an ordinary hint. Keep the same
            // identity and takeover checks running for the entire export.
            for _ in 0..<(exporting ? 140 : 50) {
                do { try await Task.sleep(for: .milliseconds(80)) } catch { return }
                guard let self, Self.inputCounts() == stamp,
                      placement.current,
                      self.sessionPanel?.frame.intersects(rect) != true,
                      let next = await self.checkedHit(mark, at: anchor, revision: token),
                      CFEqual(original.element, next.element), Self.inputCounts() == stamp else { break }
            }
            if self?.revision == token { self?.hide() }
        }
    }

    func hide() {
        revision = UUID()
        lastElement = nil
        expiry?.cancel()
        expiry = nil
        panel?.orderOut(nil)
        panel = nil
    }
}

private final class ResultArrow: NSView {
    var fromLeft = false
    var tip: CGFloat = 0
    var label = ""

    override func draw(_ dirtyRect: NSRect) {
        let cyan = NSColor(srgbRed: 0.54, green: 0.9, blue: 1, alpha: 1)
        let shadow = NSColor(srgbRed: 0.04, green: 0.1, blue: 0.19, alpha: 0.85)
        let x = fromLeft ? bounds.width - 5 : 5
        let dx: CGFloat = fromLeft ? -1 : 1
        let dy: CGFloat = tip > 44 ? -1 : 1
        let end = NSPoint(x: x, y: tip)
        let path = NSBezierPath()
        path.lineCapStyle = .round
        path.lineJoinStyle = .round
        path.move(to: NSPoint(x: x + dx * 155, y: end.y + dy * 17))
        path.curve(to: end, controlPoint1: NSPoint(x: x + dx * 115, y: end.y - dy * 16),
                   controlPoint2: NSPoint(x: x + dx * 47, y: end.y - dy * 13))
        path.move(to: NSPoint(x: x + dx * 14, y: end.y + dy * 5))
        path.line(to: end)
        path.line(to: NSPoint(x: x + dx * 9, y: end.y - dy * 11))
        for (color, width) in [(shadow, 5.5), (cyan, 3.1)] {
            color.setStroke()
            path.lineWidth = width
            path.stroke()
        }
        let font = NSFont(name: "BradleyHandITCTT-Bold", size: 22) ?? NSFont.systemFont(ofSize: 20, weight: .medium)
        let paragraph = NSMutableParagraphStyle()
        paragraph.lineBreakMode = .byTruncatingTail
        paragraph.alignment = fromLeft ? .left : .right
        let rect = CGRect(x: 6, y: dy > 0 ? bounds.height - 32 : 2, width: bounds.width - 12, height: 30)
        (label as NSString).draw(in: rect, withAttributes: [.font: font, .foregroundColor: cyan,
            .strokeWidth: -3, .strokeColor: shadow, .paragraphStyle: paragraph])
    }
}

/// Feedback only. Even a transparent window over the control would
/// invalidate the controller's occlusion check, so point from beside it.
@MainActor
final class ActionCursor {
    weak var sessionPanel: NSPanel?
    private var panel: NSPanel?
    var visible: Bool { panel?.isVisible == true }
    var visiblePanel: NSPanel? { visible ? panel : nil }

    fileprivate static func surface(_ frame: CGRect) -> NSPanel {
        let drawing = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel],
                              backing: .buffered, defer: false)
        drawing.level = .floating
        drawing.hasShadow = false
        drawing.hidesOnDeactivate = false
        drawing.ignoresMouseEvents = true
        drawing.isOpaque = false
        drawing.backgroundColor = .clear
        drawing.collectionBehavior = [.transient, .ignoresCycle, .fullScreenAuxiliary]
        return drawing
    }

    func show(_ rect: CGRect, label: String) {
        hide()
        guard !rect.isEmpty, !label.isEmpty,
              let screen = NSScreen.screens.first(where: { $0.visibleFrame.contains(rect) }),
              let area = ResultMark.placement(for: rect, in: screen.visibleFrame, avoiding: sessionPanel?.frame)
        else { return }
        let drawing = Self.surface(area)
        let art = CursorArt(frame: area, target: rect, label: label)
        drawing.contentView = art
        panel = drawing
        drawing.orderFrontRegardless()
        art.animate()
    }

    func finish() {
        guard let art = panel?.contentView as? CursorArt else { return hide() }
        art.animate(completed: true) { [weak self, weak art] in
            if self?.panel?.contentView === art { self?.hide() }
        }
    }

    func hide() {
        panel?.orderOut(nil)
        panel = nil
    }
}

private final class CursorArt: NSView {
    private let label: String
    private let edge: CGFloat
    private let center: CGFloat
    private let direction: CGFloat
    private let halfHeight: CGFloat
    private var progress: CGFloat = 1
    private var completed = false
    private var motion: Task<Void, Never>?

    init(frame: CGRect, target: CGRect, label: String) {
        self.label = label
        let left = frame.maxX < target.minX
        edge = left ? frame.width - 2 : 2
        direction = left ? -1 : 1
        center = target.midY - frame.minY
        halfHeight = min(17, target.height / 2)
        super.init(frame: CGRect(origin: .zero, size: frame.size))
        setAccessibilityElement(false)
    }

    required init?(coder: NSCoder) { nil }

    func animate(completed: Bool = false, then done: (() -> Void)? = nil) {
        motion?.cancel()
        self.completed = completed
        let still = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        progress = still ? 1 : 0
        needsDisplay = true
        guard !still || completed else { return }
        let start = ContinuousClock.now
        let duration = Duration.milliseconds(completed ? 380 : 125)
        motion = Task { [weak self] in
            repeat {
                do { try await Task.sleep(for: still ? duration : .milliseconds(16)) } catch { return }
                guard let self, self.window?.isVisible == true else { return }
                self.progress = min(1, start.duration(to: .now) / duration)
                self.needsDisplay = true
            } while (self?.progress ?? 1) < 1
            done?()
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        let accent = completed ? NSColor(srgbRed: 0.13, green: 0.72, blue: 0.52, alpha: 1)
                               : NSColor(srgbRed: 0.48, green: 0.32, blue: 0.95, alpha: 1)
        let vertical: CGFloat = center > bounds.midY ? -1 : 1
        func point(_ x: CGFloat, _ y: CGFloat) -> NSPoint {
            NSPoint(x: edge + direction * x, y: center + vertical * y)
        }
        let shadow = NSShadow()
        shadow.shadowBlurRadius = 4
        shadow.shadowOffset = NSSize(width: 0, height: -1)
        shadow.shadowColor = NSColor.black.withAlphaComponent(0.45)
        shadow.set()

        // A fixed edge cue identifies the target even before the glide ends.
        let cue = NSBezierPath()
        cue.move(to: point(0, -halfHeight))
        cue.line(to: point(0, halfHeight))
        cue.lineCapStyle = .round
        cue.lineWidth = 3
        accent.setStroke()
        cue.stroke()

        let remaining: CGFloat = completed ? 0 : pow(1 - progress, 3)
        let x = 5 + remaining * 20
        let y = remaining * 3
        if remaining > 0 {
            for i in 1...4 {
                let d = CGFloat(i)
                let dot = point(x + 16 + d * 5, y + 7 - d)
                accent.withAlphaComponent((1 - d / 5) * min(1, remaining * 6)).setFill()
                NSBezierPath(ovalIn: NSRect(x: dot.x - 2, y: dot.y - 2, width: 4, height: 4)).fill()
            }
        }
        let arrow = NSBezierPath()
        arrow.move(to: point(x, y))
        arrow.line(to: point(x + 21, y + 5))
        arrow.line(to: point(x + 12, y + 10))
        arrow.line(to: point(x + 7, y + 19))
        arrow.close()
        arrow.lineJoinStyle = .round
        arrow.lineWidth = 1.6
        accent.setFill()
        arrow.fill()
        NSColor.white.setStroke()
        arrow.stroke()

        let text = (completed ? "Verified" : label) as NSString
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 13, weight: .semibold),
            .foregroundColor: NSColor.white, .paragraphStyle: style
        ]
        let width = min(bounds.width - 62, ceil(text.size(withAttributes: attributes).width) + 26)
        let anchor = point(52, 24)
        let chip = CGRect(x: direction > 0 ? anchor.x : anchor.x - width,
                          y: anchor.y - 13, width: width, height: 26)
        let pill = NSBezierPath(roundedRect: chip, xRadius: 13, yRadius: 13)
        NSColor(calibratedWhite: 0.09, alpha: 0.96).setFill()
        pill.fill()
        NSShadow().set()
        NSColor.white.withAlphaComponent(0.25).setStroke()
        pill.stroke()
        text.draw(in: chip.insetBy(dx: 12, dy: 5), withAttributes: attributes)
        if completed && progress < 1 {
            let radius = 4 + 15 * progress
            let origin = point(6, 4)
            let ring = NSBezierPath(ovalIn: CGRect(x: origin.x - radius, y: origin.y - radius,
                                                    width: radius * 2, height: radius * 2))
            accent.withAlphaComponent(1 - progress).setStroke()
            ring.lineWidth = 2
            ring.stroke()
        }
    }
}
