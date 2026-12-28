import AppKit
import ApplicationServices

// Opt-in desktop test. Move the pointer only over the test engine's HUD,
// press a named AX button on its process and target only disposable Practice windows.
@main
struct LiveRecording {
  enum Problem: Error {
    case missingFixture, notReady, wrongFocus, noHUD, noPin, noPinHint, wrongPinHelp, noText,
      strayText
  }
  static func read(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    AXUIElementCopyAttributeValue(element, key as CFString, &value)
    return value
  }

  static func find(_ el: AXUIElement, _ role: String, _ title: String? = nil, depth: Int = 0)
    -> AXUIElement?
  {
    guard depth < 23 else { return nil }
    if read(el, "AXRole") as? String == role
      && (title.map { (read(el, "AXTitle") as? String)?.hasPrefix($0) == true } ?? true)
    {
      return el
    }
    for child in read(el, "AXChildren") as? [AXUIElement] ?? [] {
      if let match = find(child, role, title, depth: depth + 1) { return match }
    }
    return nil
  }

  static func wait(_ ready: () -> Bool) -> Bool {
    for _ in 0..<65 {
      if ready() { return true }
      RunLoop.current.run(until: Date().addingTimeInterval(0.06))
    }
    return false
  }

  static func overlay(_ pid: pid_t, width: Double, height: Double) -> CGPoint? {
    let list =
      CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] ?? []
    for item in list where item["kCGWindowOwnerPID"] as? Int32 == pid {
      guard let rect = item["kCGWindowBounds"] as? [String: Double],
        rect["Width"] == width, rect["Height"] == height, let x = rect["X"], let y = rect["Y"]
      else { continue }
      return CGPoint(x: x + width / 2, y: y + height / 2)
    }
    return nil
  }

  static func center(_ button: AXUIElement) -> CGPoint? {
    guard let origin = read(button, "AXPosition"), CFGetTypeID(origin) == AXValueGetTypeID(),
      let size = read(button, "AXSize"), CFGetTypeID(size) == AXValueGetTypeID()
    else { return nil }
    var point = CGPoint.zero
    var extent = CGSize.zero
    guard AXValueGetValue(origin as! AXValue, .cgPoint, &point),
      AXValueGetValue(size as! AXValue, .cgSize, &extent),
      extent.width > 0, extent.height > 0
    else { return nil }
    return CGPoint(x: point.x + extent.width / 2, y: point.y + extent.height / 2)
  }

  static func move(to point: CGPoint) {
    CGEvent(
      mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: point, mouseButton: .left
    )?.post(tap: .cghidEventTap)
  }

  @MainActor static func main() {
    do {
      try exercise()
    } catch {
      FileHandle.standardError.write(Data("Recording test failed: \(error)\n".utf8))
      exit(1)
    }
  }

  @MainActor static func exercise() throws {
    let args = CommandLine.arguments
    let env = ProcessInfo.processInfo.environment
    // NSRunningApplication may spell the temporary directory /var while
    // the launcher passes /private/var. Both must resolve to our fixture.
    func matches(_ app: NSRunningApplication?, _ path: String) -> Bool {
      app?.executableURL?.resolvingSymlinksInPath().path
        == URL(fileURLWithPath: path).resolvingSymlinksInPath().path
    }
    guard args.count == 4, let pid = pid_t(args[1]), let dir = env["FLOW_ENGINE_DIR"],
      dir.hasSuffix("/engine"),
      env["HEX_AUDIO_FIXTURE"] == String(dir.dropLast(7)) + "/voice.wav",
      env["HEX_NO_AUDIO"] == "1",
      matches(NSRunningApplication(processIdentifier: pid), args[2])
    else { throw Problem.missingFixture }
    let engine = AXUIElementCreateApplication(pid)
    func run(_ action: String) throws {
      let command = Process()
      command.executableURL = URL(fileURLWithPath: args[2])
      command.arguments = ["dictation", action, "--json"]
      command.standardOutput = FileHandle.nullDevice
      try command.run()
      command.waitUntilExit()
      guard command.terminationStatus == 0 else { throw Problem.notReady }
    }
    func launchPractice() throws -> Process {
      let fixture = Process()
      fixture.executableURL = URL(fileURLWithPath: args[3])
      fixture.standardInput = Pipe()
      try fixture.run()
      return fixture
    }

    func focused(_ app: NSRunningApplication, _ editor: AXUIElement) -> Bool {
      app.isActive
        && NSWorkspace.shared.frontmostApplication?.processIdentifier == app.processIdentifier
        && read(editor, "AXFocused") as? Bool == true
    }

    func focus(_ app: NSRunningApplication, _ editor: AXUIElement) throws {
      app.activate()
      AXUIElementSetAttributeValue(editor, "AXFocused" as CFString, kCFBooleanTrue)
      guard wait({ focused(app, editor) }) else { throw Problem.wrongFocus }
    }

    let fixture = try launchPractice()
    defer { if fixture.isRunning { fixture.terminate() } }
    let other = try launchPractice()
    defer { if other.isRunning { other.terminate() } }
    let practice = AXUIElementCreateApplication(fixture.processIdentifier)
    let secondary = AXUIElementCreateApplication(other.processIdentifier)
    guard wait({ find(practice, "AXTextField") != nil && find(secondary, "AXTextField") != nil }),
      let editor = find(practice, "AXTextField"),
      let otherEditor = find(secondary, "AXTextField"),
      let app = NSRunningApplication(processIdentifier: fixture.processIdentifier),
      let otherApp = NSRunningApplication(processIdentifier: other.processIdentifier),
      matches(app, args[3]), matches(otherApp, args[3]),
      let name = app.localizedName, !name.isEmpty,
      app.processIdentifier != otherApp.processIdentifier
    else { throw Problem.missingFixture }
    let sentinel = "Untouched second window"
    guard
      AXUIElementSetAttributeValue(otherEditor, "AXValue" as CFString, sentinel as CFString)
        == .success,
      read(otherEditor, "AXValue") as? String == sentinel
    else { throw Problem.missingFixture }
    func startInFirstWindow() throws {
      try focus(app, editor)
      guard read(editor, "AXValue") as? String == "" else { throw Problem.strayText }
      try run("start")
    }

    func finishInSecondWindow(pinned: Bool) throws {
      try focus(otherApp, otherEditor)
      RunLoop.current.run(until: Date().addingTimeInterval(2.1))
      guard fixture.isRunning, other.isRunning, !app.isActive, focused(otherApp, otherEditor),
        !pinned || hasDestination()
      else { throw Problem.wrongFocus }
      try run("stop")
      guard wait({ (read(editor, "AXValue") as? String ?? "").lowercased().contains("blue") }) else {
        throw Problem.noText
      }
      guard read(otherEditor, "AXValue") as? String == sentinel else { throw Problem.strayText }
      guard pinned ? focused(otherApp, otherEditor) : wait({ focused(app, editor) }) else {
        throw Problem.wrongFocus
      }
    }

    let action = "Unpin dictation from "
    func hasDestination() -> Bool {
      guard let pinned = find(engine, "AXButton", action + name),
        let label = read(pinned, "AXTitle") as? String,
        let help = read(pinned, "AXHelp") as? String
      else { return false }
      return help == "Pinned to " + label.dropFirst(action.count)
    }
    let saved = CGEvent(source: nil)?.location
    defer { if let saved { CGWarpMouseCursorPosition(saved) } }
    // With Return to app on, an ordinary paste must reactivate the starting
    // process. A pinned paste into the very same editor should leave focus alone.
    try startInFirstWindow()
    defer { try? run("cancel") }
    RunLoop.current.run(until: Date().addingTimeInterval(0.9))
    guard focused(app, editor) else { throw Problem.wrongFocus }
    try finishInSecondWindow(pinned: false)
    print("Return to app brought the starting Practice process forward for ordinary dictation.")
    guard AXUIElementSetAttributeValue(editor, "AXValue" as CFString, "" as CFString) == .success
    else { throw Problem.missingFixture }

    try startInFirstWindow()
    guard wait({ overlay(pid, width: 320, height: 128) != nil }),
      let bar = overlay(pid, width: 320, height: 128)
    else { throw Problem.noHUD }
    RunLoop.current.run(until: Date().addingTimeInterval(0.55))
    move(to: bar)
    let title = "Pin dictation"
    guard wait({ find(engine, "AXButton", title) != nil }), app.isActive else {
      throw Problem.noPin
    }
    // Let the wing finish expanding before aiming at its moving button.
    RunLoop.current.run(until: Date().addingTimeInterval(0.3))
    guard let button = find(engine, "AXButton", title), let pin = center(button)
    else { throw Problem.noPin }
    move(to: pin)
    guard wait({ overlay(pid, width: 560, height: 44) != nil }) else { throw Problem.noPinHint }
    guard app.isActive, AXUIElementPerformAction(button, "AXPress" as CFString) == .success
    else { throw Problem.noPin }
    guard wait(hasDestination), app.isActive else { throw Problem.wrongPinHelp }
    guard overlay(pid, width: 560, height: 44) != nil else { throw Problem.noPinHint }
    try finishInSecondWindow(pinned: true)
    print("Pin inserted only into the first Practice window while the second kept focus.")
  }
}
