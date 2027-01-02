import AppKit
import Combine

/// Display-only observer. No UI callback can advance a plan or issue input.
@MainActor
final class ActionFeedback {
    let cursor = ActionCursor()
    private let observer = ResultMark()
    private var turns: AnyCancellable?
    private var actions: AnyCancellable?
    private var tracking: Task<Void, Never>?
    private var verified = false

    func attach(_ model: VoiceModel, panel: NSPanel) {
        cursor.sessionPanel = panel
        turns = model.$task.sink { [weak self] task in
            guard let self else { return }
            self.clear()
            self.actions = task?.$liveAction.sink { [weak self, weak task] row in
                guard let self, let task else { return }
                if let row {
                    self.track(row, for: task)
                } else if task.stage == .finished, task.outcome == "verified",
                          task.cleanupWarning == nil, task.guidance == nil,
                          task.receipts.last?.outcome == "verified", self.cursor.visible {
                    self.verified = true
                } else {
                    self.clear()
                }
            }
        }
    }

    func detach() {
        actions = nil
        turns = nil
        clear()
    }

    private func clear() {
        verified = false
        tracking?.cancel()
        tracking = nil
        cursor.hide()
    }

    static func binding(_ row: ReviewRow, pid: Int32, window: UInt32?) -> TaskGuidance? {
        guard row.classification == .routine, row.routine_eligible == true,
              let mark = row.cursor, mark.pid == pid, mark.window_id > 0, window == nil || window == mark.window_id,
              mark.operation == row.operation, mark.identity?.isEmpty == false,
              mark.identity == row.identity, mark.role == row.role, mark.generation ?? 0 > 0,
              let box = row.bounds, box.x == mark.bounds.x, box.y == mark.bounds.y,
              box.width == mark.bounds.width, box.height == mark.bounds.height,
              !mark.label.isEmpty, mark.label.utf8.count <= 256 else { return nil }
        return mark
    }

    private func track(_ row: ReviewRow, for task: FlowTask) {
        clear()
        guard !task.options.browser, !task.options.applications,
              let mark = Self.binding(row, pid: task.target.id, window: task.options.windowID) else { return }
        let stamp = VoiceModel.takeoverStamp()
        let start = ContinuousClock.now
        tracking = Task { [weak self] in
            guard let self, !Task.isCancelled, let rect = self.observer.current(mark),
                  let placement = ResultMark.Placement(rect) else { return }
            var original: AXUIElement?
            var finishing = false
            repeat {
                let hit = await self.observer.trackedElement(mark, at: rect)
                guard !Task.isCancelled else { return }
                guard let hit, original.map({ CFEqual($0, hit) }) ?? true,
                      placement.current, VoiceModel.takeoverStamp() == stamp,
                      start.duration(to: .now) < .seconds(2) else { return self.cursor.hide() }
                if original == nil { original = hit }
                if self.verified && !finishing {
                    self.cursor.finish()
                    finishing = true
                }
                if let overlay = self.cursor.visiblePanel {
                    if self.cursor.sessionPanel?.frame.intersects(overlay.frame) == true {
                        return self.cursor.hide()
                    }
                } else {
                    guard start.duration(to: .now) < .milliseconds(100) else { return }
                    self.cursor.show(placement.target, label: FlowTask.actionLabel(row.operation))
                }
                do { try await Task.sleep(for: .milliseconds(55)) } catch { return }
            } while self.cursor.visible && !Task.isCancelled
        }
    }
}
