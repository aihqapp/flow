import Darwin
import Foundation

// A disposable helper peer for reviewed tasks. Exercise both transport
// channels, including the cleanup acknowledgment on interruption.
protocol PlanFixture {}

extension PlanFixture {
    typealias Object = [String: Any]

    static func prompt(_ id: Int = 1, _ kind: String = "plan", revision: Int = 1, current: Int = 1) -> Object {
        let rows: [Object] = ["Blue", "Green"].enumerated().map { index, label in
            ["ordinal": index + 1, "operation": "activate", "target": label, "values": "",
             "effect": "Count increases by one", "proof": "Read back the counter",
             "classification": kind == "sensitive" && index + 1 == current ? "sensitive" : "routine"]
        }
        return ["event": kind == "question" ? "question" : "review", "scope": "Sample window",
                "session": "run", "revision": revision, "prompt": "p\(id)", "token": "t\(id)",
                "kind": kind, "expires_in_ms": 300000, "reason": "Fixture",
                "text": "Check the proposed work", "total": kind == "share" ? 0 : 2,
                "rows": kind == "share" || kind == "question" ? [] : Array(rows.dropFirst(current - 1)), "current": current]
    }

    static func emit(_ object: Object) throws {
        var data = try JSONSerialization.data(withJSONObject: object)
        data.append(10)
        FileHandle.standardOutput.write(data)
    }

    static func request(_ expected: String? = nil) throws -> Object {
        let data = Data((readLine() ?? "").utf8)
        let object = try JSONSerialization.jsonObject(with: data) as! Object
        if let expected { precondition(object["op"] as? String == expected) }
        return object
    }

    static func interrupted(_ response: InputCleanup = .neverStarted) {
        var byte: UInt8 = 0
        precondition(Darwin.read(2, &byte, 1) == 1 && byte == 33)
        if response != .missing {
            byte = response.rawValue
            precondition(Darwin.write(2, &byte, 1) == 1)
        }
    }

    static func decision(_ prompt: Int, _ choice: String, revision: Int = 1) throws {
        let item = try request("decide")
        precondition(item["decision"] as? String == choice && item["session"] as? String == "run")
        precondition(item["revision"] as? Int == revision && item["prompt"] as? String == "p\(prompt)")
        precondition(item["token"] as? String == "t\(prompt)" && item["rows"] == nil)
    }
}
