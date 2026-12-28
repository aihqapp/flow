import AppKit
import ApplicationServices

// A web editor can acknowledge a write before its accessibility value settles.
// Only a consistently unchanged value permits the guarded whole-draft fallback.
enum PinReadback: Equatable {
    case delivered(String)
    case unchanged
    case uncertain

    static func verify(before: String, expected: String, insertion: NSRange,
                       read: () -> String?) -> PinReadback {
        var unchanged = true
        for attempt in 0..<20 {
            if attempt > 0 { Thread.sleep(forTimeInterval: 0.015) }
            guard let after = read() else {
                unchanged = false
                continue
            }
            if after.utf8.elementsEqual(before.utf8) { continue }
            unchanged = false
            if after.utf8.elementsEqual(expected.utf8) ||
                matchesWebSpacing(after, expected: expected, insertion: insertion) {
                return .delivered(after)
            }
        }
        return unchanged ? .unchanged : .uncertain
    }

    private static func matchesWebSpacing(_ after: String, expected: String, insertion: NSRange) -> Bool {
        // Chromium can omit a final space or expose a typed space as NBSP.
        // Never trim the original draft, ignore a newline, or match a substring.
        let length = expected.utf16.count
        let retained = after.utf16.count
        if retained != length {
            guard retained == length - 1, NSMaxRange(insertion) == length,
                  insertion.length > 1, expected.utf16.last == 32 else { return false }
        }
        for (index, pair) in zip(expected.utf16, after.utf16).enumerated() where pair.0 != pair.1 {
            guard NSLocationInRange(index, insertion), pair.0 == 32, pair.1 == 0xA0 else { return false }
        }
        return true
    }
}

// Retain a per-process fingerprint and the UTF-16 caret, never the user's draft.
// The editor can normalize a final space between two confirmed insertions.
struct ContinuousDraft: Equatable {
    let caret: Int
    private let fingerprint: Int
    private let alreadySpaced: Bool
    private let noSeparator: Bool
    private let ideographic: Bool
    let atEnd: Bool

    init?(_ text: String, caret: Int) {
        guard text.utf8.count <= 128 * 1024, caret >= 0, caret <= text.utf16.count,
              let position = String.Index(text.utf16.index(text.utf16.startIndex, offsetBy: caret), within: text)
        else { return nil }
        var hash = Hasher()
        Array(text.utf8).withUnsafeBytes { hash.combine(bytes: $0) }
        self.fingerprint = hash.finalize()
        self.caret = caret
        atEnd = position == text.endIndex
        let previous = text[..<position].last
        alreadySpaced = previous?.isWhitespace ?? false
        noSeparator = previous.map { "([{‘“。！？、，".contains($0) } ?? true
        ideographic = previous.map(Self.isIdeographic) ?? false
    }

    private static func isIdeographic(_ c: Character) -> Bool {
        c.unicodeScalars.contains { $0.properties.isIdeographic || (0x3040...0x30ff).contains($0.value) }
    }

    func join(_ phrase: String) -> String {
        if alreadySpaced { return String(phrase.drop(while: { $0 == " " })) }
        guard !noSeparator, let first = phrase.first, !first.isWhitespace,
              !",.!?:;)]}’”。！？、，".contains(first),
              !(ideographic && Self.isIdeographic(first)) else { return phrase }
        return " " + phrase
    }
}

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
    private var continuous: Continuous?
    private let phraseWriter = NSLock()
    private struct Continuous {
        let id: UInt64
        var pin: UInt64
        let ready = DispatchGroup()
        var editor: Target?
        var draft: ContinuousDraft?
        var begun = false
        var inserted = false
    }
    private struct Recording {
        let id: UInt64
        var destination: UInt64
        var origin: Target?
    }
    private struct Target {
        let application: NSRunningApplication
        let name: String
        let window: AXUIElement
        let field: AXUIElement
        let document: Document
        var label: String?
        var lastWebDraft: Int?
        let selection: String?
        let start: Int
        let captured: ContinuousClock.Instant
    }

    // A tab or SPA can reuse the same window and even the same composer.
    // Keep only an in-process fingerprint of the document address.
    private enum Document {
        case native
        case web(area: AXUIElement, address: Int)
        var isWeb: Bool {
            if case .web = self { return true }
            return false
        }
    }

    var token: UInt64 { lock.withLock { target == nil ? 0 : generation } }
    var selection: String? { lock.withLock { target?.selection } }
    var name: String? { lock.withLock { target?.name } }
    var displayName: String? {
        guard let saved = lock.withLock({ target }) else { return nil }
        return saved.application.isTerminated ? saved.name + " (unavailable)" : saved.label ?? saved.name
    }

    // Snapshot the intended title only when explicitly pinning. The HUD
    // reads it every frame, including after the app navigates elsewhere.
    private func label(_ saved: Target) -> String {
        let raw = read(saved.window, "AXTitle") as? String ?? ""
        let title = raw.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")
        guard !title.isEmpty, title != saved.name else { return saved.name }
        return saved.name + " · " + title.prefix(72) + (title.count > 72 ? "…" : "")
    }
    func clear() { lock.withLock { target = nil; continuous = nil } }

    // Only explicit Unpin restores the ordinary route (including Return to
    // app) for the current take. A refused pin or a frozen job stays put.
    private func unpinLocked() {
        if target != nil, recording?.destination == generation {
            recording?.destination = 0
        }
        target = nil
        continuous = nil
    }

    func unpin() { lock.withLock { unpinLocked() } }

    private func read(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, key as CFString, &value) == .success else { return nil }
        return value
    }

    private func child(_ element: AXUIElement, _ key: String) -> AXUIElement? {
        guard let value = read(element, key), CFGetTypeID(value) == AXUIElementGetTypeID() else { return nil }
        return (value as! AXUIElement)
    }

    private func writable(_ field: AXUIElement, _ key: String) -> Bool {
        var flag = DarwinBoolean(false)
        return AXUIElementIsAttributeSettable(field, key as CFString, &flag) == .success && flag.boolValue
    }

    private func enabled(_ field: AXUIElement) -> Bool {
        var value: CFTypeRef?
        switch AXUIElementCopyAttributeValue(field, "AXEnabled" as CFString, &value) {
        case .success: return value as? Bool == true
        // Editable AppKit NSTextView omits AXEnabled. Still require write
        // access, a valid caret, the same owner, window and a nonsecure role.
        case .attributeUnsupported, .noValue: return true
        default: return false
        }
    }

    private func identify(_ field: AXUIElement, window: AXUIElement) -> Document? {
        var cursor = field
        for _ in 0..<32 {
            guard let parent = child(cursor, "AXParent"),
                  let role = read(parent, "AXRole") as? String else { return nil }
            if CFEqual(parent, window) { return .native }
            if role == "AXWebArea" {
                let url = read(parent, "AXURL")
                let address = (url as? URL)?.absoluteString ?? (url as? String)
                guard let address, !address.isEmpty else { return nil }
                return .web(area: parent, address: address.hashValue)
            }
            cursor = parent
        }
        return nil
    }

    private func sameDocument(_ saved: Target, requireFocus: Bool = true) -> Bool {
        guard let current = identify(saved.field, window: saved.window) else { return false }
        let webArea: AXUIElement
        switch (saved.document, current) {
        case (.native, .native): return true
        case let (.web(area, address), .web(now, location)) where CFEqual(area, now) && address == location:
            webArea = area
        default: return false
        }
        // A window switch after delivery cannot undo a confirmed write.
        // Check its original window and web document even for readback.
        if !requireFocus {
            guard let window = child(saved.field, "AXWindow") else { return false }
            return CFEqual(window, saved.window)
        }
        let app = AXUIElementCreateApplication(saved.application.processIdentifier)
        guard let focused = child(app, "AXFocusedUIElement") else { return false }
        if CFEqual(focused, saved.field) { return true }
        // Chromium reports the front window's editor at app level. The
        // background window must still have this editor focused in its own
        // visible page. A retained AXParent alone can refer to a hidden tab.
        guard let front = child(app, "AXFocusedWindow"), !CFEqual(front, saved.window),
              read(saved.field, "AXFocused") as? Bool == true else { return false }
        var node = webArea
        for _ in 0..<32 {
            guard let parent = child(node, "AXParent"),
                  let children = read(parent, "AXChildren") as? [AXUIElement],
                  children.contains(where: { CFEqual($0, node) }) else { return false }
            if CFEqual(parent, saved.window) { return true }
            node = parent
        }
        return false
    }

    private func editableRange(_ field: AXUIElement, window: AXUIElement, pid: pid_t) -> CFRange? {
        var owner: pid_t = 0
        guard AXUIElementGetPid(field, &owner) == .success, owner == pid,
              let parent = child(field, "AXWindow"), CFEqual(parent, window),
              let role = read(field, "AXRole") as? String, ["AXTextArea", "AXTextField"].contains(role),
              read(field, "AXSubrole") as? String != "AXSecureTextField",
              read(field, "AXProtectedContent") as? Bool != true,
              enabled(field), writable(field, "AXSelectedText") || writable(field, "AXValue"),
              let range = read(field, "AXSelectedTextRange"), CFGetTypeID(range) == AXValueGetTypeID()
        else { return nil }
        var selected = CFRange()
        guard AXValueGetValue(range as! AXValue, .cfRange, &selected),
              selected.location >= 0, selected.length >= 0 else { return nil }
        return selected
    }

    private func focusedEditor(_ owner: AXUIElement) -> AXUIElement? {
        func editor() -> AXUIElement? {
            guard let field = child(owner, "AXFocusedUIElement"),
                  let role = read(field, "AXRole") as? String,
                  ["AXTextArea", "AXTextField"].contains(role) else { return nil }
            return field
        }
        if let focused = editor() { return focused }
        // Chromium starts its native accessibility tree when assistive
        // software requests the application role. Electron also recognizes
        // AXManualAccessibility. Neither requires a browser launch flag.
        guard read(owner, "AXRole") as? String == "AXApplication" else { return nil }
        AXUIElementSetAttributeValue(owner, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        for _ in 0..<6 {
            Thread.sleep(forTimeInterval: 0.02)
            if let focused = editor() { return focused }
        }
        return nil
    }

    private func resolve(_ app: NSRunningApplication, selection: Bool) -> Target? {
        let pid = app.processIdentifier
        guard pid > 0, pid != getpid(), !app.isTerminated, let name = app.localizedName else { return nil }
        let element = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(element, 0.25)
        guard let window = child(element, "AXFocusedWindow"),
              let field = focusedEditor(element),
              let range = editableRange(field, window: window, pid: pid) else { return nil }
        var source: String?
        if selection {
            guard writable(field, "AXSelectedText"), range.length > 0, range.length <= 48 * 1024,
                  let value = read(field, "AXSelectedText") as? String,
                  value.utf16.count == range.length, value.utf8.count <= 48 * 1024 else { return nil }
            source = value
        } else if range.length != 0 { return nil }
        guard let document = identify(field, window: window),
              document.isWeb || writable(field, "AXSelectedText") else { return nil }
        return Target(application: app, name: name, window: window, field: field, document: document,
                      selection: source, start: range.location, captured: .now)
    }

    func capture(_ app: NSRunningApplication, selection: Bool = false) -> Bool {
        guard var resolved = resolve(app, selection: selection) else { return false }
        if !selection { resolved.label = label(resolved) }
        lock.withLock {
            generation &+= 1
            target = resolved
            continuous = nil
        }
        return true
    }

    // Keep AX off the audio thread. Only Continuous dictation additionally
    // fingerprints the initial editor, including with a hidden recording bar.
    func beginRecording(allowButton: Bool, trackPhrases: Bool) {
        let (id, pinned, ready) = lock.withLock {
            recordingID &+= 1
            let pin = target == nil ? 0 : generation
            recording = Recording(id: recordingID, destination: pin)
            continuous = trackPhrases ? Continuous(id: recordingID, pin: pin) : nil
            continuous?.ready.enter()
            return (recordingID, target, continuous?.ready)
        }
        guard trackPhrases || (allowButton && pinned == nil) else { return }
        let app = pinned?.application ?? NSWorkspace.shared.frontmostApplication
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            defer { ready?.leave() }
            guard let self, let app, !app.isTerminated,
                  self.lock.withLock({ self.recordingID == id }),
                  let origin = pinned ?? self.resolve(app, selection: false) else { return }
            let draft = trackPhrases ? self.fingerprint(origin) : nil
            self.lock.withLock {
                if self.recording?.id == id, allowButton, pinned == nil { self.recording?.origin = origin }
                if self.continuous?.id == id {
                    self.continuous?.editor = origin
                    self.continuous?.draft = draft
                }
            }
        }
    }

    private func fingerprint(_ saved: Target) -> ContinuousDraft? {
        guard sameDocument(saved),
              let range = editableRange(saved.field, window: saved.window, pid: saved.application.processIdentifier),
              range.length == 0, let value = read(saved.field, "AXValue") as? String else { return nil }
        return ContinuousDraft(value, caret: range.location)
    }

    var activeRecording: UInt64 { lock.withLock { recording?.id ?? 0 } }
    var refused: Bool { lock.withLock { recording?.destination == UInt64.max } }

    @MainActor func toggleRecording(_ id: UInt64) -> Bool {
        guard let current = lock.withLock({ recording }), current.id == id else { return false }
        let remove = token != 0
        // A HUD click or switching apps must never choose a new field.
        let candidate = current.origin.flatMap { origin -> Target? in
            guard !origin.application.isTerminated, sameDocument(origin),
                  editableRange(origin.field, window: origin.window,
                                pid: origin.application.processIdentifier)?.length == 0 else { return nil }
            var pinned = origin
            pinned.label = label(origin)
            return pinned
        }
        return lock.withLock {
            guard recording?.id == id else { return false }
            if remove {
                unpinLocked()
            } else {
                guard let candidate else {
                    // On refusal, never paste into whatever happened to gain focus.
                    recording?.destination = .max
                    continuous = nil
                    return false
                }
                generation &+= 1
                target = candidate
                recording?.destination = generation
                // A Pin on the recording bar always refers to the original
                // editor. Only accept the change before any phrase lands.
                if continuous?.inserted == false { continuous?.pin = generation }
                else { continuous = nil }
            }
            return true
        }
    }

    func finishRecording() -> UInt64 {
        lock.withLock {
            defer { recording = nil }
            // A short take can reach its first phrase after Stop. A plain
            // hold never claims this snapshot, so release it after a grace period.
            if let session = continuous, !session.begun {
                let id = session.id
                DispatchQueue.global().asyncAfter(deadline: .now() + 30) { [weak self] in
                    guard let self else { return }
                    self.lock.withLock {
                        if self.continuous?.id == id, self.continuous?.begun == false { self.continuous = nil }
                    }
                }
            }
            return recording?.destination ?? 0
        }
    }

    func beginContinuous(_ id: UInt64) -> UInt64 {
        lock.withLock {
            guard continuous?.id == id, continuous?.begun == false else { return 0 }
            continuous?.begun = true
            return id
        }
    }

    func isUnpinned(_ id: UInt64) -> Bool {
        lock.withLock { continuous?.id == id && continuous?.pin == 0 && target == nil }
    }

    func endContinuous(_ id: UInt64) {
        lock.withLock {
            if continuous?.id == id { continuous = nil }
        }
    }

    // Serialize readback and draft advancement on the output side only.
    // An uncertain write or changed destination invalidates the entire run.
    func append(_ words: String, id: UInt64) -> Bool {
        phraseWriter.withLock {
            guard let ready = lock.withLock({ continuous?.id == id ? continuous?.ready : nil }),
                  ready.wait(timeout: .now() + 0.5) == .success,
                  let session = lock.withLock({ continuous }), session.id == id, session.begun,
                  let saved = session.editor, let draft = session.draft,
                  !saved.application.isTerminated, !words.allSatisfy(\.isWhitespace),
                  insertVerified(session.inserted || draft.atEnd ? draft.join(words) : words, at: draft.caret, into: saved,
                                 token: session.pin, session: session)
            else {
                endContinuous(id)
                return false
            }
            return true
        }
    }

    private func focused(_ saved: Target) -> Bool {
        let pid = saved.application.processIdentifier
        let app = AXUIElementCreateApplication(pid)
        guard let field = child(app, "AXFocusedUIElement"), CFEqual(field, saved.field),
              let window = child(app, "AXFocusedWindow"), CFEqual(window, saved.window),
              NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return false }
        return true
    }

    func insert(_ text: String, token: UInt64) -> Bool {
        guard let saved = lock.withLock({ generation == token ? target : nil }), !saved.application.isTerminated else { return false }
        let pid = saved.application.processIdentifier
        // AX addresses the retained editor directly, even behind another app.
        // Never activate a window, synthesize Return, or fall back to Cmd-V.
        guard sameDocument(saved),
              let range = editableRange(saved.field, window: saved.window, pid: pid) else { return false }
        if let original = saved.selection {
            guard saved.captured.duration(to: .now) < .seconds(120),
                  range.location == saved.start, range.length == original.utf16.count,
                  let actual = read(saved.field, "AXSelectedText") as? String,
                  actual.utf8.elementsEqual(original.utf8) else { return false }
        } else if range.length != 0 { return false }
        if saved.document.isWeb, saved.selection == nil {
            return insertVerified(text, at: range.location, into: saved, token: token)
        }
        return lock.withLock {
            guard generation == token, target != nil else { return false }
            if saved.selection != nil { target = nil }
            return AXUIElementSetAttributeValue(saved.field, "AXSelectedText" as CFString, text as CFString) == .success
        }
    }

    // Chromium accepts AXSelectedText but can silently discard it in a
    // background contenteditable. Read back the addressed editor, never the
    // clipboard. Only allow whole-value writes for a blank composer or the
    // exact unmodified plain draft we just produced, never a user's draft.
    private func insertVerified(_ text: String, at caret: Int, into saved: Target, token: UInt64,
                                session: Continuous? = nil) -> Bool {
        // Called under lock immediately before each setter. A later recording
        // or Unpin can invalidate this job even after capture finished.
        func current() -> Bool {
            if let session {
                guard continuous?.id == session.id, continuous?.pin == token else { return false }
            }
            return token == 0 ? session != nil && target == nil : generation == token && target != nil
        }
        let field = saved.field
        if session != nil {
            guard lock.withLock(current), sameDocument(saved),
                  let range = editableRange(field, window: saved.window, pid: saved.application.processIdentifier),
                  range.location == caret, range.length == 0 else { return false }
        }
        guard let before = read(field, "AXValue") as? String,
              before.utf8.count <= 128 * 1024, caret <= before.utf16.count else { return false }
        if let session, session.draft != ContinuousDraft(before, caret: caret) { return false }
        // An empty paragraph containing <br> exposes a single newline.
        let placeholder = saved.document.isWeb && before == "\n" && caret == 0
        let owned = before.isEmpty || placeholder || before.hashValue == saved.lastWebDraft
        let expected = placeholder ? text : (before as NSString).replacingCharacters(
            in: NSRange(location: caret, length: 0), with: text)
        func unchanged() -> Bool {
            guard let range = editableRange(field, window: saved.window, pid: saved.application.processIdentifier),
                  range.location == caret, range.length == 0, sameDocument(saved),
                  let value = read(field, "AXValue") as? String else { return false }
            return value.utf8.elementsEqual(before.utf8) && (token != 0 || focused(saved))
        }
        let insertion = NSRange(location: caret, length: text.utf16.count)
        func readback() -> PinReadback {
            let result = PinReadback.verify(before: before, expected: expected, insertion: insertion) {
                read(field, "AXValue") as? String
            }
            guard lock.withLock(current), sameDocument(saved, requireFocus: false) else { return .uncertain }
            return result
        }
        func remember(_ actual: String) {
            let draft = session.flatMap { _ in
                ContinuousDraft(actual, caret: min(NSMaxRange(insertion), actual.utf16.count))
            }
            lock.withLock {
                guard current() else { return }
                if session != nil {
                    continuous?.draft = draft
                    continuous?.inserted = true
                    if saved.document.isWeb && owned { continuous?.editor?.lastWebDraft = actual.hashValue }
                }
                if saved.document.isWeb && owned && token != 0 { target?.lastWebDraft = actual.hashValue }
            }
        }
        guard lock.withLock(current), unchanged() else { return false }
        if writable(field, "AXSelectedText") {
            let status = lock.withLock { () -> AXError in
                guard current() else { return .invalidUIElement }
                return AXUIElementSetAttributeValue(field, "AXSelectedText" as CFString, text as CFString)
            }
            // A timed-out setter may still have delivered. Verify, never retry.
            guard status == .success || status == .cannotComplete else { return false }
            switch readback() {
            case .delivered(let actual):
                remember(actual)
                return true
            case .unchanged where status == .success: break
            default: return false
            }
        }
        guard saved.document.isWeb, owned,
              writable(field, "AXValue"), writable(field, "AXSelectedTextRange"),
              unchanged() else { return false }
        let status = lock.withLock { () -> AXError in
            guard current() else { return .invalidUIElement }
            return AXUIElementSetAttributeValue(field, "AXValue" as CFString, expected as CFString)
        }
        guard status == .success || status == .cannotComplete,
              case .delivered(let actual) = readback() else { return false }
        remember(actual)
        // Restoring the caret is best effort. An editor can reject a range
        // change in the background even after it accepted all of the words.
        var cursor = CFRange(location: min(NSMaxRange(insertion), actual.utf16.count), length: 0)
        if lock.withLock(current), sameDocument(saved), token != 0 || focused(saved),
           let value = read(field, "AXValue") as? String, value.utf8.elementsEqual(actual.utf8),
           let position = AXValueCreate(.cfRange, &cursor) {
            lock.withLock {
                guard current() else { return }
                _ = AXUIElementSetAttributeValue(field, "AXSelectedTextRange" as CFString, position)
            }
        }
        return true
    }
}

@_cdecl("flow_pin_begin")
public func flowPinBegin(_ allowButton: Bool, _ continuous: Bool = false) {
    DictationPin.shared.beginRecording(allowButton: allowButton, trackPhrases: continuous)
}

@_cdecl("flow_continuous_begin")
public func flowContinuousBegin(_ recording: UInt64) -> UInt64 {
    DictationPin.shared.beginContinuous(recording)
}

@_cdecl("flow_continuous_insert")
public func flowContinuousInsert(_ id: UInt64, _ bytes: UnsafePointer<UInt8>, _ length: Int) -> Bool {
    guard id != 0, length > 0, length <= 128 * 1024,
          let words = String(bytes: UnsafeBufferPointer(start: bytes, count: length), encoding: .utf8) else {
        DictationPin.shared.endContinuous(id)
        return false
    }
    return DictationPin.shared.append(words, id: id)
}

@_cdecl("flow_continuous_unpinned")
public func flowContinuousUnpinned(_ id: UInt64) -> Bool {
    DictationPin.shared.isUnpinned(id)
}

@_cdecl("flow_continuous_end")
public func flowContinuousEnd(_ id: UInt64) { DictationPin.shared.endContinuous(id) }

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
    if pin.token != 0 { pin.unpin(); return }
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
    copyLabel(DictationPin.shared.name, to: buffer, capacity: capacity)
}

private func copyLabel(_ value: String?, to buffer: UnsafeMutablePointer<UInt8>, capacity: Int) -> Int {
    guard let name = value, name.utf8.count <= capacity else { return 0 }
    for (index, byte) in name.utf8.enumerated() { buffer[index] = byte }
    return name.utf8.count
}

@_cdecl("flow_pin_display_name")
public func flowPinDisplayName(_ buffer: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    copyLabel(DictationPin.shared.displayName, to: buffer, capacity: capacity)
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
