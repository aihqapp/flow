using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Documents;
using System.Windows.Media;

namespace Flow
{
    // Provider output only creates text and fixed WPF styles. No XAML, URI
    // activation, embedded images or network-backed document elements.
    internal sealed class FormattedReply
    {
        internal readonly Section Content = new Section();
        readonly List<int> offsets = new List<int>();
        readonly List<TextElement> passages = new List<TextElement>();
        readonly StringBuilder words = new StringBuilder();
        internal string Speech { get { return words.ToString(); } }
        int remaining = 4096;
        TextElement active;
        Brush original;
        static readonly FontFamily Mono = new FontFamily("Consolas");
        static readonly Brush Rail = Kit.Color("#F0F3F6");
        static readonly Brush Reading = Kit.Color("#E9E5FF");

        static Regex Pattern(string expression)
        {
            return new Regex(expression, RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(75));
        }
        const string CodeSpan = @"(?<!\x60)(?<ticks>\x60+)(?!\x60)(?<code>.+?)(?<!\x60)\k<ticks>(?!\x60)";
        static readonly Regex CellCode = Pattern(@"\G" + CodeSpan);
        static readonly Regex Token = Pattern(
            @"(?<escape>\\[\\*_~\x60\[\]|])|" + CodeSpan + "|" +
            @"(?<link>!?\[(?<label>[^\]]*)\]\((?:[^()]|\([^()]*\))*\))|" +
            @"(?<bold>\*\*[^*]+\*\*|(?<!\w)__[^_]+__(?!\w))|(?<strike>~~[^~]+~~)|" +
            @"(?<italic>\*[^*\s](?:[^*]*?[^*\s])?\*|(?<!\w)_[^_\s](?:[^_]*?[^_\s])?_(?!\w))");
        static readonly Regex Address = Pattern(@"(?i)\b(?:[a-z][a-z0-9+.-]{0,30}://|mailto:|www\.)\S+");
        static readonly Regex Tag = Pattern(@"<[/!a-zA-Z][^<>]*>");
        static readonly Regex Spaces = Pattern(@"\s+");
        static readonly Regex Marker = Pattern(@"^(?<indent> *)(?<mark>[-*+]|\d{1,9}[.)])\s+");
        static readonly Regex Heading = Pattern(@"^(#{1,6})[ \t]+");
        static readonly Regex ClosingHeading = Pattern(@"[ \t]+#+$");
        static readonly Regex Fence = Pattern(@"^ {0,3}(\x60{3,}|~{3,})");
        static readonly Regex Separator = Pattern(@"^:?-{3,}:?$");
        static readonly Regex Divider = Pattern(@"^(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,})$");

        internal static FormattedReply Render(string source)
        {
            var result = new FormattedReply();
            // Avoid an unbounded visual tree, including for single-character
            // deltas. Oversized content remains selectable and silent.
            try {
                if (source.Length <= 65536 && result.Parse(source.Replace("\r\n", "\n").Replace('\r','\n').Split('\n')))
                    return result;
            } catch (RegexMatchTimeoutException) { }
            result = new FormattedReply();
            result.Content.Blocks.Add(new Paragraph(new Run(source)));
            return result;
        }

        internal void Highlight(int position)
        {
            int index = offsets.BinarySearch(position);
            if (index < 0) index = ~index - 1;
            TextElement next = index < 0 ? null : passages[index];
            if (next == active) return;
            if (active != null) active.Background = original;
            active = next;
            if (active != null) {
                original = active.Background;
                active.Background = Reading;
                active.BringIntoView();
            }
        }

        void Passage(TextElement target, string text)
        {
            if (text.Length == 0) return;
            if (words.Length > 0) words.Append('\n');
            offsets.Add(words.Length);
            passages.Add(target);
            words.Append(text);
        }

        string Inline(Paragraph p, string line)
        {
            var plain = new StringBuilder();
            int start = 0;
            foreach (Match m in Token.Matches(line)) {
                if (--remaining < 0) return "";
                string prefix = line.Substring(start, m.Index - start);
                if (prefix.Length > 0) p.Inlines.Add(new Run(prefix));
                plain.Append(prefix);
                start = m.Index + m.Length;
                var run = new Run();
                if (m.Groups["link"].Success) {
                    run.Text = m.Groups["label"].Value;
                    run.Foreground = Brushes.DarkSlateBlue;
                    run.FontWeight = FontWeights.Medium;
                } else if (m.Groups["escape"].Success) {
                    run.Text = m.Value.Substring(1);
                } else if (m.Groups["code"].Success) {
                    run.Text = m.Groups["code"].Value;
                    if (run.Text.StartsWith(" ") && run.Text.EndsWith(" ") && run.Text.Trim(' ').Length > 0)
                        run.Text = run.Text.Substring(1, run.Text.Length - 2);
                    run.FontFamily = Mono;
                    run.Background = Rail;
                } else {
                    int trim = m.Groups["bold"].Success || m.Groups["strike"].Success ? 2 : 1;
                    run.Text = m.Value.Substring(trim, m.Length - 2 * trim);
                    if (m.Groups["bold"].Success) run.FontWeight = FontWeights.Bold;
                    else if (m.Groups["strike"].Success) run.TextDecorations = TextDecorations.Strikethrough;
                    else run.FontStyle = FontStyles.Italic;
                }
                p.Inlines.Add(run);
                plain.Append(run.Text);
            }
            string tail = line.Substring(start);
            if (tail.Length > 0) p.Inlines.Add(new Run(tail));
            plain.Append(tail);
            return Spaces.Replace(Address.Replace(Tag.Replace(plain.ToString(), ""), ""), " ").Trim();
        }

        // Split only unescaped separators outside inline code.
        static string[] Cells(string line)
        {
            line = line.Trim();
            var columns = new List<string>();
            int start = line.StartsWith("|") ? 1 : 0;
            int codeEnd = 0;
            for (int i = start; i < line.Length; i++) {
                if (i < codeEnd) continue;
                if (line[i] == '\\') { i++; continue; }
                if (line[i] == '\x60') {
                    Match token = CellCode.Match(line, i);
                    if (token.Success)
                        codeEnd = i + token.Length;
                    else
                        while (i + 1 < line.Length && line[i + 1] == '\x60') i++;
                } else if (line[i] == '|') {
                    columns.Add(line.Substring(start, i - start).Trim());
                    start = i + 1;
                }
            }
            if (start < line.Length) columns.Add(line.Substring(start).Trim());
            return columns.ToArray();
        }

        bool TryTable(string[] lines, ref int i)
        {
            if (i + 1 >= lines.Length || !lines[i].Contains("|") || !lines[i+1].Contains("|")) return false;
            string[] rules = Cells(lines[i+1]), cells = Cells(lines[i]);
            if (rules.Length == 0 || rules.Length > 16 || cells.Length != rules.Length ||
                !rules.All(x => Separator.IsMatch(x))) return false;
            var table = new Table { CellSpacing = 1, Background = Brushes.Gainsboro, Margin = new Thickness(0,6,0,8) };
            var group = new TableRowGroup();
            table.RowGroups.Add(group);
            Content.Blocks.Add(table);
            int start = i;
            for (int row = start; row < lines.Length; row++) {
                if (row == start + 1) { i = row; continue; }
                if (!lines[row].Contains("|")) break;
                cells = Cells(lines[row]);
                // Keep an over-wide row visible as prose instead of dropping cells.
                if (cells.Length > rules.Length) break;
                i = row;
                bool header = row == start;
                var tr = new TableRow { Background = header ? Rail : Brushes.White,
                    FontWeight = header ? FontWeights.SemiBold : FontWeights.Normal };
                group.Rows.Add(tr);
                var spoken = new List<string>();
                for (int column = 0; column < rules.Length; column++) {
                    if ((remaining -= 3) < 0) return true;
                    var p = new Paragraph { Margin = new Thickness(0) };
                    if (rules[column].EndsWith(":"))
                        p.TextAlignment = rules[column].StartsWith(":") ? TextAlignment.Center : TextAlignment.Right;
                    spoken.Add(Inline(p, column < cells.Length ? cells[column] : ""));
                    tr.Cells.Add(new TableCell(p) { Padding = new Thickness(7,4,7,4) });
                }
                Passage(tr, String.Join(", ", spoken.Where(s => s.Length > 0)));
            }
            return true;
        }

        bool Parse(string[] lines)
        {
            if (lines.Length > 1500) return false;
            bool code = false, script = false;
            var listIndents = new Stack<int>();
            for (int i = 0; i < lines.Length; i++) {
                if (--remaining < 0) return false;
                string line = lines[i].Replace("\t","    ");
                string value = line.Trim();
                if (value.Length == 0) continue;
                int indent = line.Length - line.TrimStart(' ').Length;
                while (listIndents.Count > 0 && listIndents.Peek() > indent) listIndents.Pop();
                int listIndent = listIndents.Count == 0 ? 0 : listIndents.Peek();
                var fence = Fence.Match(line);
                if (fence.Success) {
                    string marker = fence.Groups[1].Value;
                    int first = i + 1;
                    while (++i < lines.Length) {
                        string end = lines[i].Trim();
                        if (end.StartsWith(marker, StringComparison.Ordinal) && end.Trim(marker[0]).Length == 0) break;
                    }
                    AddCode(String.Join("\n",lines,first,i-first));
                    code = true;
                    continue;
                }
                var item = Marker.Match(line);
                int codeIndent = listIndent + 4;
                if (!script && indent >= codeIndent && !item.Success &&
                    (i == 0 || String.IsNullOrWhiteSpace(lines[i-1]))) {
                    var codeLines = new List<string>();
                    for (; i < lines.Length; i++) {
                        string codeLine = lines[i];
                        int columns = 0, prefix = 0;
                        while (columns < codeIndent && prefix < codeLine.Length &&
                               (codeLine[prefix] == ' ' || codeLine[prefix] == '\t'))
                            columns += codeLine[prefix++] == '\t' ? 4 : 1;
                        if (columns >= codeIndent)
                            codeLines.Add(new string(' ', columns - codeIndent) + codeLine.Substring(prefix));
                        else if (String.IsNullOrWhiteSpace(codeLine)) codeLines.Add("");
                        else break;
                    }
                    AddCode(String.Join("\n", codeLines).TrimEnd('\n'));
                    code = true;
                    i--;
                    continue;
                }
                if (!script && TryTable(lines, ref i)) continue;
                var p = new Paragraph { Margin = new Thickness(0,2,0,4) };
                if (listIndent > 0) p.Margin = new Thickness(24 * listIndents.Count,2,0,4);
                Content.Blocks.Add(p);
                var heading = Heading.Match(value);
                if (heading.Success) {
                    int level = heading.Groups[1].Length;
                    p.FontSize = level == 1 ? 23 : level == 2 ? 19 : 16;
                    p.FontWeight = FontWeights.SemiBold;
                    p.Margin = new Thickness(0,9,0,4);
                    value = ClosingHeading.Replace(value.Substring(heading.Length), "");
                } else if (Divider.IsMatch(value)) {
                    p.BorderBrush = Brushes.Gainsboro;
                    p.BorderThickness = new Thickness(0,1,0,0);
                    p.FontSize = 1;
                    continue;
                } else if (item.Success) {
                    if (!script) listIndents.Push(item.Length);
                    string mark = item.Groups["mark"].Value;
                    p.Margin = new Thickness(24 + Math.Min(item.Groups["indent"].Length / 2, 5)*20,2,0,2);
                    p.TextIndent = -20;
                    p.Inlines.Add(new Run(mark.Length == 1 ? "•  " : mark + "  ") { Foreground = Brushes.SlateGray });
                    value = line.Substring(item.Length);
                } else if (value.StartsWith("> ")) {
                    p.BorderBrush = Brushes.SlateGray;
                    p.BorderThickness = new Thickness(3,0,0,0);
                    p.Padding = new Thickness(10,0,0,0);
                    value = value.Substring(2);
                }
                if (value.IndexOf("<script", StringComparison.OrdinalIgnoreCase) >= 0) script = true;
                string spoken = Inline(p,value);
                if (!script) Passage(p,spoken);
                if (value.IndexOf("</script>", StringComparison.OrdinalIgnoreCase) >= 0) script = false;
            }
            if (words.Length == 0 && code) words.Append("The code is on screen.");
            return remaining >= 0;
        }

        void AddCode(string text)
        {
            Content.Blocks.Add(new Paragraph(new Run(text)) {
                FontFamily = Mono, FontSize = 14, Background = Rail,
                Padding = new Thickness(10), Margin = new Thickness(0,5,0,8) });
        }
    }
}
