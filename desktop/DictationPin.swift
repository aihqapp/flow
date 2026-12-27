import AppKit
import ApplicationServices

// Only a deliberate menu or recording bar action pins a destination. The output worker
// receives a generation, never permission to paste wherever focus is later.
final class DictationPin {
    static let shared = DictationPin()
    static let transform = DictationPin()
    private let lock = NSLock()
    private var generation: UInt64 = 0
    private var target: Target?
    private var recordingID: UInt64 = 0
    private var recording: Recording?
    private struct Recording {
        let id: UInt64
        var destination: UInt64
        var origin: AXUIElement?
    }
    private struct Target {
        let application: NSRunningApplication
        let name: String
        let window: AXUIElement
        let field: AXUIElement
        let selection: String?
        let start: Int
        let captured: ContinuousClock.Instant
    }

    var token: UInt64 { lock.withLock { target == nil ? 0 : generation } }
    var selection: String? { lock.withLock { target?.selection } }
    var name: String? { lock.withLock { target?.name } }
    func clear() { lock.withLock { target = nil } }

    private func read(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, key as CFString, &value) == .success else { return nil }
        return value
    }

    private func child(_ element: AXUIElement, _ key: String) -> AXUIElement? {
        guard let value = read(element, key), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return (value as! AXUIElement)
    }

    private func editableRange(_ field: AXUIElement, window: AXUIElement, pid: pid_t) -> CFRange? {
        var owner: pid_t = 0
        var writable = DarwinBoolean(false)
        guard AXUIElementGetPid(field, &owner) == .success, owner == pid,
              let parent = child(field, "AXWindow"), CFEqual(parent, window),
              let role = read(field, "AXRole") as? String, ["AXTextArea", "AXTextField"].contains(role),
              read(field, "AXSubrole") as? String != "AXSecureTextField",
              read(field, "AXEnabled") as? Bool == true,
              AXUIElementIsAttributeSettable(field, "AXSelectedText" as CFString, &writable) == .success,
              writable.boolValue,
              let range = read(field, "AXSelectedTextRange"), CFGetTypeID(range) == AXValueGetTypeID()
        else { return nil }
        var selected = CFRange()
        guard AXValueGetValue(range as! AXValue, .cfRange, &selected),
              selected.location >= 0, selected.length >= 0 else { return nil }
        return selected
    }

    private func resolve(_ app: NSRunningApplication, selection: Bool) -> Target? {
        let pid = app.processIdentifier
        guard pid > 0, pid != getpid(), !app.isTerminated, let name = app.localizedName else { return nil }
        let element = AXUIElementCreateApplication(pid)
        guard let window = child(element, "AXFocusedWindow"),
              let field = child(element, "AXFocusedUIElement"),
              let range = editableRange(field, window: window, pid: pid) else { return nil }
        var source: String?
        if selection {
            guard range.length > 0, range.length <= 48 * 1024,
                  let value = read(field, "AXSelectedText") as? String,
                  value.utf16.count == range.length, value.utf8.count <= 48 * 1024 else { return nil }
            source = value
        } else if range.length != 0 { return nil }
        return Target(application: app, name: name, window: window, field: field,
                      selection: source, start: range.location, captured: .now)
    }

    func capture(_ app: NSRunningApplication, selection: Bool = false) -> Bool {
        guard let resolved = resolve(app, selection: selection) else { return false }
        lock.withLock {
            generation &+= 1
            target = resolved
        }
        return true
    }

    // Snapshot only the field identity, never its text. Keep AX work off the
    // audio thread. Outdated callbacks cannot arm a later recording.
    func beginRecording(allowButton: Bool) {
        let id = lock.withLock {
            recordingID &+= 1
            recording = Recording(id: recordingID, destination: target == nil ? 0 : generation)
            return recordingID
        }
        guard allowButton else { return }
        let app = NSWorkspace.shared.frontmostApplication
        guard let app, app.processIdentifier != getpid() else { return }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self, self.activeRecording == id, !app.isTerminated else { return }
            let owner = AXUIElementCreateApplication(app.processIdentifier)
            AXUIElementSetMessagingTimeout(owner, 0.25)
            let field = self.child(owner, "AXFocusedUIElement")
            self.lock.withLock {
                if self.recording?.id == id { self.recording?.origin = field }
            }
        }
    }

    var activeRecording: UInt64 { lock.withLock { recording?.id ?? 0 } }
    var refused: Bool { lock.withLock { recording?.destination == UInt64.max } }

    @MainActor func toggleRecording(_ id: UInt64) -> Bool {
        guard let current = lock.withLock({ recording }), current.id == id else { return false }
        let remove = token != 0
        let candidate = remove ? nil : NSWorkspace.shared.frontmostApplication.flatMap { resolve($0, selection: false) }
        return lock.withLock {
            guard recording?.id == id else { return false }
            if remove {
                target = nil
                recording?.destination = 0
            } else {
                guard let origin = current.origin, let candidate, CFEqual(origin, candidate.field) else {
                    // On refusal, never paste into whatever happened to gain focus.
                    recording?.destination = .max
                    return false
                }
                generation &+= 1
                target = candidate
                recording?.destination = generation
            }
            return true
        }
    }

    func finishRecording() -> UInt64 {
        lock.withLock {
            defer { recording = nil }
            return recording?.destination ?? 0
        }
    }

    func insert(_ text: String, token: UInt64) -> Bool {
        guard let saved = lock.withLock({ generation == token ? target : nil }), !saved.application.isTerminated else { return false }
        let pid = saved.application.processIdentifier
        // AX addresses the retained editor directly, even behind another app.
        // Never activate a window, synthesize Return, or fall back to Cmd-V.
        guard let range = editableRange(saved.field, window: saved.window, pid: pid) else { return false }
        if let original = saved.selection {
            guard saved.captured.duration(to: .now) < .seconds(120),
                  range.location == saved.start, range.length == original.utf16.count,
                  let actual = read(saved.field, "AXSelectedText") as? String,
                  actual.utf8.elementsEqual(original.utf8) else { return false }
        } else if range.length != 0 { return false }
        return lock.withLock {
            guard generation == token, target != nil else { return false }
            if saved.selection != nil { target = nil }
            return AXUIElementSetAttributeValue(saved.field, "AXSelectedText" as CFString, text as CFString) == .success
        }
    }
}

@_cdecl("flow_pin_begin")
public func flowPinBegin(_ allowButton: Bool) { DictationPin.shared.beginRecording(allowButton: allowButton) }

@_cdecl("flow_pin_recording")
public func flowPinRecording() -> UInt64 { DictationPin.shared.activeRecording }

@_cdecl("flow_pin_refused")
public func flowPinRefused() -> Bool { DictationPin.shared.refused }

@_cdecl("flow_pin_from_bar")
@MainActor public func flowPinFromBar(_ id: UInt64) {
    if !DictationPin.shared.toggleRecording(id) { NSSound.beep() }
}

@_cdecl("flow_pin_finish")
public func flowPinFinish() -> UInt64 { DictationPin.shared.finishRecording() }

@_cdecl("flow_pin_toggle")
@MainActor public func flowPinToggle() {
    let pin = DictationPin.shared
    if pin.token != 0 { pin.clear(); return }
    if let app = NSWorkspace.shared.frontmostApplication, pin.capture(app) { return }
    let alert = NSAlert()
    alert.messageText = "Choose an editable field to pin"
    alert.informativeText = "Place the cursor in a supported text field in another app. Clear any selection, then choose Pin dictation again. Secure fields are excluded."
    alert.runModal()
}

@_cdecl("flow_pin_token")
public func flowPinToken() -> UInt64 { DictationPin.shared.token }

@_cdecl("flow_pin_name")
public func flowPinName(_ buffer: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    guard let name = DictationPin.shared.name, name.utf8.count <= capacity else { return 0 }
    for (index, byte) in name.utf8.enumerated() { buffer[index] = byte }
    return name.utf8.count
}

@_cdecl("flow_pin_insert")
public func flowPinInsert(_ token: UInt64, _ bytes: UnsafePointer<UInt8>, _ length: Int) -> Bool {
    let text = String(decoding: UnsafeBufferPointer(start: bytes, count: length), as: UTF8.self)
    return DictationPin.shared.insert(text, token: token)
}

// Selection capture is explicit and independent of the pinned dictation field.
// The host only borrows the exact selected bytes. No clipboard read is needed.
@_cdecl("flow_selection_capture")
@MainActor public func flowSelectionCapture(_ buffer: UnsafeMutablePointer<UInt8>, _ capacity: Int, _ token: UnsafeMutablePointer<UInt64>) -> Int {
    let editor = DictationPin.transform
    editor.clear()
    guard let app = NSWorkspace.shared.frontmostApplication, editor.capture(app, selection: true),
          let words = editor.selection, words.utf8.count <= capacity else { editor.clear(); return 0 }
    token.pointee = editor.token
    for (index, byte) in words.utf8.enumerated() { buffer[index] = byte }
    return words.utf8.count
}

@_cdecl("flow_selection_replace")
@MainActor public func flowSelectionReplace(_ token: UInt64, _ bytes: UnsafePointer<UInt8>, _ length: Int) -> Bool {
    let editor = DictationPin.transform
    guard token == editor.token else { return false }
    defer { editor.clear() }
    let replacement = String(decoding: UnsafeBufferPointer(start: bytes, count: length), as: UTF8.self)
    return !replacement.isEmpty && editor.insert(replacement, token: token)
}

@_cdecl("flow_selection_clear")
@MainActor public func flowSelectionClear(_ token: UInt64) {
    if token == DictationPin.transform.token { DictationPin.transform.clear() }
}
