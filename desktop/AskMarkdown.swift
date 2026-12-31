import SwiftUI

struct SpokenPassageHighlight: View {
    static let anchor = "ask-spoken-passage"
    let active: Bool

    var body: some View {
        if active {
            RoundedRectangle(cornerRadius: 6)
                .fill(Color.violet.opacity(0.14))
                .id(Self.anchor)
        }
    }
}

struct AskMarkdown: View {
    private let source: String
    private let activePassage: Int?

    init(_ source: String, activePassage: Int? = nil) {
        self.source = source
        self.activePassage = activePassage
    }

    var body: some View {
        let reading = Reading(source)
        VStack(alignment: .leading, spacing: 10) {
            ForEach(reading.blocks.indices, id: \.self) { index in
                content(reading.blocks[index], first: index == 0, passages: reading.positions[index])
            }
        }
        .font(.system(size: 15))
        .lineSpacing(4)
        .textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func content(_ block: Block, first: Bool, passages: [Int?]) -> some View {
        let highlighted = activePassage != nil && passages.contains(activePassage)
        switch block {
        case let .heading(text, level):
            Text(text)
                .font(.system(size: level == 1 ? 23 : level == 2 ? 19 : 16, weight: .semibold))
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, first ? 0 : 9)
                .accessibilityAddTraits(.isHeader)
                .background(SpokenPassageHighlight(active: highlighted))
        case let .paragraph(text, marker, indent):
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if let marker {
                    Text(verbatim: marker).fontWeight(.medium).foregroundStyle(Color.muted)
                        .frame(minWidth: 16, alignment: .trailing)
                }
                Text(text).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.leading, CGFloat(min(5, max(0, indent - (marker == nil ? 0 : 1)))) * 24)
            .background(SpokenPassageHighlight(active: highlighted))
        case let .code(code):
            ScrollView(.horizontal) {
                Text(verbatim: code).font(.system(size: 13, design: .monospaced))
                    .fixedSize().padding(12)
            }
            .background(Color.rail, in: RoundedRectangle(cornerRadius: 9))
        case .divider:
            Divider()
        case let .table(table):
            tableView(table, passages: passages)
        }
    }

    private func tableView(_ table: AnswerTable, passages: [Int?]) -> some View {
        let minimum = CGFloat(table.columns.count) * 120
        let compactLabel = table.columns.count > 1 && table.rows.allSatisfy { $0[0].characters.count < 13 }
        let grid = VStack(alignment: .leading, spacing: 0) {
            ForEach(table.rows.indices, id: \.self) { row in
                HStack(alignment: .top, spacing: 0) {
                    ForEach(table.columns.indices, id: \.self) { column in
                        let alignment = table.columns[column].alignment
                        Text(table.rows[row][column])
                            .font(.system(size: 14, weight: row == 0 ? .semibold : .regular))
                            .multilineTextAlignment(alignment == .right ? .trailing : alignment == .center ? .center : .leading)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, 12).padding(.vertical, 9)
                            .frame(minWidth: 120, maxWidth: compactLabel && column == 0 ? 120 : .infinity,
                                   alignment: alignment == .right ? .topTrailing : alignment == .center ? .top : .topLeading)
                    }
                }
                .background(SpokenPassageHighlight(active: activePassage != nil && passages[row] == activePassage))
                .background(row == 0 ? Color.wash : row.isMultiple(of: 2) ? Color.rail : Color.clear)
            }
        }
        .lineSpacing(2)
        return ViewThatFits(in: .horizontal) {
            grid.frame(minWidth: minimum, idealWidth: minimum, maxWidth: .infinity)
            ScrollView(.horizontal) { grid.frame(width: CGFloat(table.columns.count) * 165) }
        }
        .clipShape(RoundedRectangle(cornerRadius: 9))
        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(Color.hairline))
    }

    nonisolated static func spokenText(_ source: String) -> String {
        passages(source).joined(separator: "\n")
    }

    nonisolated static func passages(_ source: String) -> [String] {
        Reading(source).passages
    }
}

// Only release complete plain-prose words. Once formatting becomes ambiguous,
// let the final Markdown reader handle the rest of this answer.
struct StreamingSpeechText {
    private var prefix = ""
    private var pending = ""
    private var word = ""
    private var words = 0
    private var indentation = 0
    // Bound memory and repeated Markdown parsing even for single-character deltas.
    private var bytesLeft = 4096
    private var updatesLeft = 16

    mutating func append(_ delta: String) -> String? {
        guard bytesLeft > 0, updatesLeft > 0 else { return nil }
        bytesLeft -= delta.utf8.count
        guard bytesLeft >= 0 else { return nil }
        let previous = prefix.utf8.count
        for scalar in delta.unicodeScalars {
            pending.unicodeScalars.append(scalar)
            if scalar != " " && scalar != "\n" {
                // Reject markup, paths, shell syntax and control characters
                // immediately, even if their token straddles two deltas.
                guard CharacterSet.alphanumerics.contains(scalar) || "’'.!?,;".unicodeScalars.contains(scalar) else {
                    bytesLeft = 0
                    return nil
                }
                word.unicodeScalars.append(scalar)
                continue
            }
            if let last = word.last {
                // Periods inside words can be a hostname. A number followed
                // by a period at the beginning of a line may start a list.
                let boundary = ".!?,;".contains(last)
                let body = boundary ? word.dropLast() : word[...]
                guard body.first?.isLetter == true || body.first?.isNumber == true,
                      !body.contains(where: { ".!?,;".contains($0) }),
                      !(indentation >= 0 && word.hasSuffix(".") && body.allSatisfy(\.isNumber)) else {
                    bytesLeft = 0
                    return nil
                }
                indentation = -1
                word.removeAll(keepingCapacity: true)
                words += 1
                if words >= 7 || (words >= 3 && boundary) {
                    prefix += pending
                    pending.removeAll(keepingCapacity: true)
                    words = 0
                }
            } else if indentation >= 0 && scalar == " " {
                indentation += 1
                if indentation >= 4 {
                    bytesLeft = 0
                    return nil
                }
            }
            if scalar == "\n" { indentation = 0 }
        }
        guard prefix.utf8.count > previous else { return nil }
        updatesLeft -= 1
        return AskMarkdown.spokenText(prefix)
    }
}

// Map spoken passages to the rendered blocks and table rows, skipping silent content.
private struct Reading {
    let blocks: [Block]
    let positions: [[Int?]]
    let passages: [String]

    init(_ source: String) {
        func spoken(_ text: AttributedString) -> String {
            let plain = text.runs.compactMap { run -> String? in
                let format = run.inlinePresentationIntent ?? []
                guard !format.contains(.inlineHTML), !format.contains(.blockHTML) else { return nil }
                return String(text[run.range].characters)
            }.joined()
            return plain.replacingOccurrences(
                of: #"(?i)\b(?:[a-z][a-z0-9+.-]{0,30}://|mailto:|www\.)\S+"#,
                with: "", options: .regularExpression
            ).split(whereSeparator: \.isWhitespace).joined(separator: " ")
        }
        var words = [String]()
        func add(_ passage: String) -> Int? {
            guard !passage.isEmpty else { return nil }
            words.append(passage)
            return words.count
        }
        blocks = Block.parse(source)
        var hasCode = false
        positions = blocks.map { block in
            switch block {
            case let .heading(text, _), let .paragraph(text, _, _):
                return [add(spoken(text))]
            case let .table(table):
                return table.rows.map { row in
                    add(row.map(spoken).filter { !$0.isEmpty }.joined(separator: ", "))
                }
            case .code:
                hasCode = true
                return []
            case .divider:
                return []
            }
        }
        passages = words.isEmpty && hasCode ? ["The code is on screen."] : words
    }
}

private enum Block {
    case heading(AttributedString, level: Int)
    case paragraph(AttributedString, marker: String?, indent: Int)
    case code(String)
    case divider
    case table(AnswerTable)

    static func parse(_ source: String) -> [Block] {
        guard let document = try? AttributedString(markdown: source) else {
            return [.paragraph(AttributedString(source), marker: nil, indent: 0)]
        }
        var blocks = [Block]()
        var table: AnswerTable?
        var seenItems = Set<Int>()
        // Group by block, not by font. A single cell can contain several inline styles.
        for (intent, range) in document.runs[\.presentationIntent] {
            let parts = intent?.components ?? []
            var text = AttributedString(document[range])
            // Preserve readable labels, never activate URLs or display image attachments.
            text.link = nil
            text.imageURL = nil
            text.presentationIntent = nil
            for run in text.runs where run.inlinePresentationIntent?.contains(.code) == true {
                text[run.range].font = .system(size: 14, design: .monospaced)
                text[run.range].backgroundColor = Color.rail
            }
            if case let .tableCell(column) = parts.first?.kind, parts.count >= 3,
               case let .table(columns) = parts[2].kind, columns.indices.contains(column) {
                if table?.id != parts[2].identity {
                    let new = AnswerTable(id: parts[2].identity, columns: columns)
                    table = new
                    blocks.append(.table(new))
                }
                table?.append(text, column: column, row: parts[1])
                continue
            }
            switch parts.first?.kind {
            case let .header(level):
                blocks.append(.heading(text, level: level))
            case .codeBlock:
                var code = String(text.characters)
                if code.last == "\n" { code.removeLast() }
                blocks.append(.code(code))
            case .thematicBreak:
                blocks.append(.divider)
            default:
                var marker: String?
                if parts.count >= 3, case let .listItem(number) = parts[1].kind,
                   seenItems.insert(parts[1].identity).inserted {
                    marker = parts[2].kind == .orderedList ? "\(number)." : "•"
                }
                blocks.append(.paragraph(text, marker: marker, indent: intent?.indentationLevel ?? 0))
            }
        }
        return blocks
    }
}

private final class AnswerTable {
    let id: Int
    let columns: [PresentationIntent.TableColumn]
    private(set) var rows = [[AttributedString]]()
    private var lastRow: Int?

    init(id: Int, columns: [PresentationIntent.TableColumn]) {
        self.id = id
        self.columns = columns
    }

    func append(_ text: AttributedString, column: Int, row: PresentationIntent.IntentType) {
        // Foundation omits empty cells. Keep later values under the correct heading.
        if lastRow != row.identity {
            rows.append(Array(repeating: AttributedString(), count: columns.count))
            lastRow = row.identity
        }
        rows[rows.count - 1][column] = text
    }
}
