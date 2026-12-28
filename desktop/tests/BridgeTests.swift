import Darwin
import Foundation

// The test executable doubles as the peer. It never invokes the real client.
@main
enum BridgeTests {
    static func fixture() throws {
        func emit(_ line: String) {
            FileHandle.standardOutput.write(Data((line + "\n").utf8))
        }
        guard let line = readLine() else { return }
        let request = try JSONSerialization.jsonObject(with: Data(line.utf8)) as! [String: Any]
        switch request["mode"] as! String {
        case "turn":
            let path = ProcessInfo.processInfo.environment["PATH"]!.components(separatedBy: ":")
            precondition(path.allSatisfy { $0.hasPrefix("/") })
            precondition(path.contains("/opt/homebrew/bin") && path.contains("/usr/local/bin"))
            let line = Data(#"{"event":"recording","text":"☕"}"#.utf8)
            FileHandle.standardOutput.write(line.dropLast(3))
            usleep(20_000)
            FileHandle.standardOutput.write(line.suffix(3))
            emit("")
            precondition(readLine() == #"{"finish":true}"#)
            emit(#"{"event":"transcribing"}"#)
            emit(#"{"event":"preview"}"#)
            precondition(readLine() == #"{"approve":false}"#)
            emit(#"{"event":"cancelled"}"#)
        case "broken":
            try FileHandle.standardInput.close()
            emit(#"{"event":"preview"}"#)
            sleep(5)
        case "busy":
            emit(#"{"event":"recording","text":"\#(getpid())"}"#)
            sleep(5)
        case "oversize":
            FileHandle.standardOutput.write(Data(repeating: 65, count: 16 * 1024 * 1024 + 1))
            sleep(5)
        case "partial":
            FileHandle.standardOutput.write(Data(#"{"event":"answer"}"#.utf8))
        case "bad":
            emit("sensitive invalid payload")
        case "exit":
            fputs("sensitive diagnostic", stderr)
            exit(1)
        case "fast":
            emit(#"{"event":"answer"}"#)
        case "activity":
            emit(#"{"event":"progress","stage":"planning"}"#)
            emit(#"{"event":"progress","stage":"working","activity":{"command":-1,"read":1,"search":0,"agent":0,"tool":0,"last":"read"}}"#)
            emit(#"{"event":"progress","stage":"working","activity":{"command":1,"read":0,"search":0,"agent":0,"tool":0,"last":"private"}}"#)
            emit(#"{"event":"progress","stage":"working","activity":{"command":1,"read":0,"search":0,"agent":0,"tool":0,"last":"read"}}"#)
            emit(#"{"event":"progress","stage":"finishing","activity":{"command":2,"read":1,"search":1,"agent":1,"tool":1,"last":"tool"}}"#)
            emit(#"{"event":"answer"}"#)
        default: fatalError()
        }
    }

    @MainActor
    static func waitFor(_ condition: () -> Bool) async throws {
        for _ in 0..<300 {
            if condition() { return }
            try await Task.sleep(nanoseconds: 10_000_000)
        }
        fatalError("Timed out waiting for the fixture")
    }

    @MainActor
    static func main() async throws {
        if CommandLine.arguments.dropFirst() == ["desktop"] {
            try fixture()
            return
        }
        let executable = URL(fileURLWithPath: CommandLine.arguments[0])
        let bridge = Bridge(executable: executable)
        let other = Bridge(executable: executable)
        var events = [String]()
        var fast = 0
        bridge.start(["mode": "turn", "body": String(repeating: "x", count: 200_000)]) { message in
            let event = message.event.rawValue
            events.append(event)
            if event == "recording" {
                precondition(message.text == "☕")
                bridge.send(["finish": true])
            }
            if event == "preview" { bridge.send(["approve": false]) }
        }
        for i in 1...5 {
            other.start(["mode": "fast"]) { result in
                precondition(result.event == .answer)
                fast += 1
            }
            try await waitFor { fast == i }
        }
        try await waitFor { events.count == 4 }
        precondition(events == ["recording", "transcribing", "preview", "cancelled"])

        // Invalid optional progress cannot suppress a usable answer.
        var progress = [DesktopEvent]()
        bridge.start(["mode": "activity"]) { progress.append($0) }
        try await waitFor { progress.last?.event.terminal == true }
        precondition(progress.count == 6 && progress.last?.event == .answer)
        precondition(progress.prefix(4).allSatisfy { $0.event == .progress && $0.activity?.completed == nil })
        precondition(progress[4].activity?.completed?.total == 6)
        precondition(progress[4].activity?.completed?.last == .tool)

        for mode in ["bad", "partial", "exit", "broken", "oversize", "missing"] {
            let client = mode == "missing" ? Bridge(executable: executable.appendingPathComponent("missing")) : bridge
            var errors = 0
            client.start(["mode": mode]) { message in
                if message.event == .preview {
                    client.send(["approve": false])
                    return
                }
                precondition(message.event == .error)
                precondition(!message.text!.contains("sensitive"))
                errors += 1
            }
            try await waitFor { errors == 1 }
        }

        var rejected = false
        bridge.start(["mode": "fast", "body": String(repeating: "x", count: 2 * 1024 * 1024)]) {
            rejected = $0.event == .error
        }
        try await waitFor { rejected }

        // Already queued events must not escape after an immediate replacement.
        bridge.start(["mode": "fast"]) { _ in fatalError("Stale reply") }
        for replace in [false, true] {
            var pid: Int32?
            bridge.start(["mode": "busy"]) { message in
                precondition(pid == nil)
                pid = message.text.flatMap { Int32($0) }
            }
            try await waitFor { pid != nil }
            bridge.send(["body": String(repeating: "x", count: 500_000)])
            try await Task.sleep(nanoseconds: 50_000_000)
            if replace {
                bridge.start(["mode": "fast"]) { result in
                    precondition(result.event == .answer)
                    fast += 1
                }
                try await waitFor { fast == 6 }
            } else {
                bridge.cancel()
            }
            try await waitFor { kill(pid!, 0) == -1 && errno == ESRCH }
        }
        print("Bridge tests passed")
    }
}
