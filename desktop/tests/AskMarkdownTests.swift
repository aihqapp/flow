import SwiftUI

@main
enum AskMarkdownTests {
    @MainActor
    static func main() {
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
