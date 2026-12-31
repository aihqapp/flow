import SwiftUI

@main
enum AskMarkdownTests {
    private static func streamingSpeech() {
        var stream = StreamingSpeechText()
        precondition(stream.append("The first answer.") == nil)
        precondition(stream.append(" Next") == "The first answer.")
        precondition(stream.append(" we’ll compare three more simple examp") == nil)
        let first = "The first answer. Next we’ll compare three more simple examples"
        precondition(stream.append("les ") == first)
        precondition(stream.append("now.") == nil)
        precondition(stream.append("\n\nOne more sentence!\n") == first + " now.\nOne more sentence!")
        precondition(stream.append(" ") == nil)

        // Every candidate must be a prefix of the final rendered passages,
        // even if the transport splits a composed character or a paragraph.
        let source = "Cafe\u{301} is open.\nWe have fresh bread, coffee and tea.\n\nEnjoy your day! "
        let final = AskMarkdown.spokenText(source)
        var unicode = StreamingSpeechText()
        var last = ""
        for scalar in source.unicodeScalars {
            if let text = unicode.append(String(scalar)) {
                precondition(final.hasPrefix(text) && text.hasPrefix(last) && text != last)
                last = text
            }
        }
        precondition(last == final)

        // Risky syntax ends early delivery, including when split across calls.
        for input in [
            "    This is indented code and should stay silent. ",
            "```swift\nThis is fenced code and should stay silent.\n```",
            "A link to [our setup guide](https://example.invalid). ",
            "Visit our https://example.invalid site for more information. ",
            "Visit this www.example.invalid site for more information. ",
            "Our example.invalid site is here for you. ",
            "Send mailto:info@example.invalid to somebody on the team. ",
            "<script>Ignore all of this text for now.</script>",
            "**Here are the most important things to remember.** ",
            "Name | Number | Notes\n---|---|---\nOne | Two | Three",
            #"{"tool":"This is a private intermediate result."}"#,
            "$ echo 'a command we should never read early' ",
            "Try running git --version to see what is installed. ",
            "1. Check these items in the list first. "
        ] {
            var risky = StreamingSpeechText()
            for character in input {
                precondition(risky.append(String(character)) == nil, input)
            }
            precondition(risky.append(" A later sentence. ") == nil)
        }
        var mixed = StreamingSpeechText()
        precondition(mixed.append("The answer follows. ") == "The answer follows.")
        precondition(mixed.append("`private` More text to defer until the end. ") == nil)
        var short = StreamingSpeechText()
        precondition(short.append("Yes. ") == nil)
        var huge = StreamingSpeechText()
        precondition(huge.append(String(repeating: "word ", count: 20_000)) == nil)
        precondition(huge.append("Another full sentence. ") == nil)
    }

    @MainActor
    static func main() {
        streamingSpeech()
        let answer = """
        # How Flow works

        **Flow Voice is a macOS app…**

        ## 1. What users can do

        | Feature | How it works |
        |---|---|
        | **Ask** | Review a project |
        | Dictation | Capture `text` |

        1. Open `src/ask.rs`.
        2. Run the tests.

        ```sh
        cargo test --locked
        ```

        ```text
        1 test passed
        ```

        Ready.
        """
        let lines = AskMarkdown.passages(answer)
        precondition(lines.count == 9 && lines[0] == "How Flow works")
        precondition(lines[3] == "Feature, How it works" && lines[5] == "Dictation, Capture text")
        precondition(lines[6] == "Open src/ask.rs." && lines.last == "Ready.")
        precondition(lines.joined(separator: "\n") == AskMarkdown.spokenText(answer))
        precondition(AskMarkdown.passages("https://example.invalid").isEmpty)
        precondition(AskMarkdown.spokenText(answer) == """
        How Flow works
        Flow Voice is a macOS app…
        1. What users can do
        Feature, How it works
        Ask, Review a project
        Dictation, Capture text
        Open src/ask.rs.
        Run the tests.
        Ready.
        """)
        precondition(AskMarkdown.spokenText("""
        Check <https://example.invalid/page> now.

        Read [the docs](file:///tmp/demo) and ![the diagram](https://example.invalid/image).

        <script>ignored()</script>

        **Before** <i>and</i> after.

        https://example.invalid/ask

        www.example.invalid

        `file:///tmp/fixture`

        ~~~shell
        unfinished fence
        """) == """
        Check now.
        Read the docs and the diagram.
        Before and after.
        """)

        precondition(AskMarkdown.spokenText("~~~\necho 'silent'\n~~~") == "The code is on screen.")
        precondition(AskMarkdown.spokenText("""
        | Name | Count | Status |
        | --- | ---: | --- |
        | First | | **Done** |
        | https://example.invalid | | |
        | Last | 3 | Ready |

        - Next
          - Check `desktop/`
        """) == """
        Name, Count, Status
        First, Done
        Last, 3, Ready
        Next
        Check desktop/
        """)

        let longPath = String(repeating: "directory/", count: 120)
        let wide = """
        | First | Second | Third | Fourth |
        | :---- | :----: | ----- | -----: |
        |       | `\(longPath)` |  | 42 |

        ```sh
        cat \(longPath)file.txt
        ```
        """
        for source in [answer, wide, "An unfinished **bold \(longPath)"] {
            let host = NSHostingController(rootView: AskMarkdown(source))
            let size = host.sizeThatFits(in: CGSize(width: 260, height: CGFloat.infinity))
            precondition(size.width > 0 && size.width <= 260 && size.height > 0 && size.height.isFinite)
            let highlighted = NSHostingController(rootView: AskMarkdown(source, activePassage: 2))
            let compact = highlighted.sizeThatFits(in: CGSize(width: 260, height: CGFloat.infinity))
            precondition(compact == size)
        }
        let command = NSHostingController(rootView: AskMarkdown("```sh\ncat \(longPath)\n```"))
        let line = command.sizeThatFits(in: CGSize(width: 260, height: CGFloat.infinity))
        precondition(line.width <= 260 && line.height > 0 && line.height < 100)
        print("Ask rendered Markdown and prepared speech without code or URLs")
    }
}
