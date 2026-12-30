import AppKit
import ApplicationServices

// Opt in on a test Mac with Accessibility access. Pass the plans build's
// FlowPractice executable. Only this new process receives AX actions.
@main
enum PracticeAXTests {
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ description: String) { self.description = description }
    }

    static func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
        return value
    }

    static func number(_ element: AXUIElement, _ name: String) -> Int? {
        guard let value = attribute(element, name), CFGetTypeID(value) == CFNumberGetTypeID() else { return nil }
        return value as? Int
    }

    static func bounds(_ element: AXUIElement) throws -> CGRect {
        guard let position = attribute(element, "AXPosition"), CFGetTypeID(position) == AXValueGetTypeID(),
              let size = attribute(element, "AXSize"), CFGetTypeID(size) == AXValueGetTypeID() else {
            throw Failure("Missing AX bounds")
        }
        var rect = CGRect.zero
        guard AXValueGetValue(position as! AXValue, .cgPoint, &rect.origin),
              AXValueGetValue(size as! AXValue, .cgSize, &rect.size), !rect.isEmpty else {
            throw Failure("Invalid AX bounds")
        }
        return rect
    }

    static func check(_ fixture: Process) throws {
        let pid = fixture.processIdentifier
        let app = AXUIElementCreateApplication(pid)
        let deadline = Date().addingTimeInterval(5)
        while fixture.isRunning && Date() < deadline && (attribute(app, "AXWindows") as? [AXUIElement])?.count != 1 {
            Thread.sleep(forTimeInterval: 0.05)
        }
        guard fixture.isRunning, let windows = attribute(app, "AXWindows") as? [AXUIElement], windows.count == 1 else {
            throw Failure("Expected one visible Practice window")
        }
        let window = try bounds(windows[0])
        var queue: [(AXUIElement, AXUIElement?)] = [(windows[0], nil)]
        var counters = [String: AXUIElement]()
        var buttons = [String: AXUIElement]()
        var labels = [AXUIElement]()
        while let (node, parent) = queue.popLast() {
            var owner: pid_t = 0
            guard AXUIElementGetPid(node, &owner) == .success, owner == pid else { throw Failure("Unexpected AX owner") }
            let children = attribute(node, "AXChildren") as? [AXUIElement] ?? []
            queue += children.map { ($0, node) }
            let role = attribute(node, "AXRole") as? String
            if role == "AXStaticText" { labels.append(node) }
            guard role == "AXButton",
                  let name = ["AXTitle", "AXDescription"].compactMap({ attribute(node, $0) as? String })
                    .first(where: { !$0.isEmpty }), ["Blue", "Green", "Reset"].contains(name) else { continue }
            guard buttons.updateValue(node, forKey: name) == nil else { throw Failure("Duplicate button") }
            if name == "Reset" {
                guard attribute(node, "AXSubrole") as? String != "AXIncrementArrow" else {
                    throw Failure("Reset must not claim to increment")
                }
                continue
            }
            var actions: CFArray?
            guard let parent, attribute(parent, "AXRole") as? String == "AXIncrementor",
                  attribute(parent, "AXEnabled") as? Bool == true, attribute(parent, "AXHidden") as? Bool != true,
                  attribute(node, "AXSubrole") as? String == "AXIncrementArrow",
                  attribute(node, "AXEnabled") as? Bool == true, attribute(node, "AXHidden") as? Bool != true,
                  let link = attribute(parent, "AXIncrementButton"), CFEqual(link, node),
                  let back = attribute(node, "AXParent"), CFEqual(back, parent),
                  number(parent, "AXValueIncrement") == 1, number(parent, "AXValue") == 0,
                  (number(parent, "AXMaxValue") ?? 0) >= 2,
                  AXUIElementCopyActionNames(node, &actions) == .success,
                  (actions as? [String])?.contains("AXPress") == true,
                  try window.contains(bounds(parent)), try bounds(parent).contains(bounds(node)) else {
                throw Failure("Missing verified increment operation for \(name)")
            }
            counters[name] = parent
        }
        guard buttons.count == 3, let blue = counters["Blue"], let green = counters["Green"], !CFEqual(blue, green) else {
            throw Failure("Practice requires two independently linked counters and Reset")
        }
        for (color, b, g, sequence) in [("Blue", 1, 0, "Blue"), ("Green", 1, 1, "Blue → Green"),
                                        ("Blue", 2, 1, "Blue → Green → Blue"), ("Reset", 0, 0, "Reset")] {
            guard fixture.isRunning, let button = buttons[color],
                  AXUIElementPerformAction(button, "AXPress" as CFString) == .success else {
                throw Failure("Could not press \(color)")
            }
            let until = Date().addingTimeInterval(2)
            repeat {
                let text = labels.compactMap { attribute($0, "AXValue") as? String }
                if number(blue, "AXValue") == b, number(green, "AXValue") == g,
                   text.contains(String(b + g)), text.contains(sequence) { break }
                guard Date() < until else { throw Failure("Incorrect counter, total or order after \(color)") }
                Thread.sleep(forTimeInterval: 0.02)
            } while true
        }
    }

    static func main() {
        do { try run() }
        catch {
            FileHandle.standardError.write(Data("Practice check failed: \(error)\n".utf8))
            exit(1)
        }
    }

    static func run() throws {
        guard CommandLine.arguments.count == 2, AXIsProcessTrusted() else {
            throw Failure("Pass a FlowPractice binary and run with Accessibility access")
        }
        let executable = URL(fileURLWithPath: CommandLine.arguments[1])
        guard executable.lastPathComponent == "FlowPractice" else { throw Failure("Expected FlowPractice") }
        let fixture = Process()
        fixture.executableURL = executable
        let input = Pipe()
        fixture.standardInput = input
        try fixture.run()
        defer {
            try? input.fileHandleForWriting.close()
            fixture.waitUntilExit()
        }
        try check(fixture)
        print("Practice AX links, counts, press order and reset passed.")
    }
}
