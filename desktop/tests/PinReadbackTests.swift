import Foundation

@main
enum PinReadbackTests {
    static func main() {
        let draft = "A 🐈"
        func verify(_ words: String, _ samples: String?...) -> PinReadback {
            let range = NSRange(location: draft.utf16.count, length: words.utf16.count)
            var index = 0
            return PinReadback.verify(before: draft, expected: draft + words, insertion: range) {
                defer { index = min(index + 1, samples.count - 1) }
                return samples[index]
            }
        }

        let result = "A 🐈 sat down"
        let nonbreaking = "A 🐈 sat\u{a0}down"
        precondition(verify(" sat down ", result) == .delivered(result))
        precondition(verify(" sat down", nonbreaking) == .delivered(nonbreaking))
        precondition(verify(" sat down", draft, draft, result) == .delivered(result))
        precondition(verify(" sat down", "A 🐈 sat") == .uncertain)
        precondition(verify(" sat down", "A\u{a0}🐈 sat down") == .uncertain)
        precondition(verify(" sat down", nil) == .uncertain)
        // Only an editor that stayed unchanged can permit a fallback write.
        precondition(verify(" sat down", "Another draft", draft) == .uncertain)
        precondition(verify(" sat down", draft) == .unchanged)
        // A continuation is safe only in the exact draft at the same caret.
        let continuation = ContinuousDraft(draft, caret: 4)!
        precondition(continuation == ContinuousDraft(draft, caret: 4))
        precondition(continuation != ContinuousDraft("B 🐈", caret: 4))
        precondition(continuation != ContinuousDraft(draft, caret: 2))
        precondition(ContinuousDraft(draft, caret: 5) == nil)
        precondition(ContinuousDraft(draft, caret: 3) == nil)
        precondition(continuation.join("sat down") == " sat down")
        precondition(continuation.join(", then") == ", then")
        precondition(ContinuousDraft(draft + " ", caret: 5)?.join("next") == "next")
        precondition(ContinuousDraft(draft + "\u{a0}", caret: 5)?.join(" next") == "next")
        precondition(ContinuousDraft("大家", caret: 2)?.join("好") == "好")
        precondition(flowContinuousBegin(0) == 0)
        precondition(!Array("invalid".utf8).withUnsafeBufferPointer { bytes in
            flowContinuousInsert(0, bytes.baseAddress!, bytes.count)
        })
        print("Pinned dictation readback tests passed")
    }
}
