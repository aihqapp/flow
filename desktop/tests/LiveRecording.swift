import AppKit
import ApplicationServices

// Opt-in desktop test. Move the pointer only over the test engine's HUD,
// press a named AX button on its process and target our own new Practice.
@main
struct LiveRecording {
  enum Problem: Error { case missingFixture, notReady, wrongFocus, noHUD, noPin, noText }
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
      && (title == nil || read(el, "AXTitle") as? String == title)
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

  static func hud(_ pid: pid_t) -> CGPoint? {
    let list =
      CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] ?? []
    for item in list where item["kCGWindowOwnerPID"] as? Int32 == pid {
      guard let rect = item["kCGWindowBounds"] as? [String: Double],
        rect["Width"] == 320, rect["Height"] == 128, let x = rect["X"], let y = rect["Y"]
      else { continue }
      return CGPoint(x: x + 160, y: y + 64)
    }
    return nil
  }

  @MainActor static func main() throws {
    let args = CommandLine.arguments
    let env = ProcessInfo.processInfo.environment
    guard let pid = pid_t(args[1]), let dir = env["FLOW_ENGINE_DIR"], dir.hasSuffix("/engine"),
      env["HEX_AUDIO_FIXTURE"] == String(dir.dropLast(7)) + "/voice.wav",
      env["HEX_NO_AUDIO"] == "1",
      NSRunningApplication(processIdentifier: pid)?.executableURL?.path == args[2]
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
    let fixture = Process()
    fixture.executableURL = URL(fileURLWithPath: args[3])
    fixture.standardInput = Pipe()
    try fixture.run()
    defer { if fixture.isRunning { fixture.terminate() } }
    let practice = AXUIElementCreateApplication(fixture.processIdentifier)
    guard wait({ find(practice, "AXTextField") != nil }),
      let editor = find(practice, "AXTextField"),
      let app = NSRunningApplication(processIdentifier: fixture.processIdentifier)
    else { throw Problem.missingFixture }
    app.activate()
    AXUIElementSetAttributeValue(editor, "AXFocused" as CFString, kCFBooleanTrue)
    guard wait({ app.isActive && read(editor, "AXFocused") as? Bool == true }) else {
      throw Problem.wrongFocus
    }
    let saved = CGEvent(source: nil)?.location
    defer { if let saved { CGWarpMouseCursorPosition(saved) } }
    try run("start")
    defer { try? run("cancel") }
    guard wait({ hud(pid) != nil }), let center = hud(pid) else { throw Problem.noHUD }
    RunLoop.current.run(until: Date().addingTimeInterval(0.55))
    CGEvent(
      mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: center, mouseButton: .left
    )?.post(tap: .cghidEventTap)
    let title = "Pin dictation to this field"
    guard wait({ find(engine, "AXButton", title) != nil }), app.isActive,
      let button = find(engine, "AXButton", title),
      AXUIElementPerformAction(button, "AXPress" as CFString) == .success,
      wait({ find(engine, "AXButton", "Unpin dictation") != nil })
    else { throw Problem.noPin }
    RunLoop.current.run(until: Date().addingTimeInterval(2.1))
    guard app.isActive, find(engine, "AXButton", "Unpin dictation") != nil else {
      throw Problem.wrongFocus
    }
    try run("stop")
    guard wait({ (read(editor, "AXValue") as? String ?? "").lowercased().contains("blue") }) else {
      throw Problem.noText
    }
    print(
      "Recording bar pinned without taking focus and inserted the synthetic phrase in Practice.")
  }
}
