using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Automation;

namespace Flow
{
    internal sealed class CalculatorActions
    {
        const string Lost = "Calculator changed or lost focus.";
        static readonly Regex Binary = new Regex(
            @"\A\s*(?<a>0|[1-9][0-9]{0,5})\s*(?<op>multiplied\s+by|divided\s+by|times|plus|minus|[x×*÷/+−-])\s*(?<b>0|[1-9][0-9]{0,5})\s*\z",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        static readonly Regex Number = new Regex(@"-?[0-9]+(?:[.,'’\u00a0\u202f\u066b\u066c ][0-9]+)*");
        static readonly Regex EmptyExpression = new Regex(@"\A[\p{L}\p{M}\s:：]*\z");

        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
        static extern int GetPackageFamilyName(IntPtr process, ref uint length, StringBuilder name);

        readonly IntPtr window;
        readonly Func<bool> cancelled;
        readonly AutomationElement root;
        readonly int[] rootId, resultsId;
        readonly int appPid;
        readonly Dictionary<char, int[]> keypad = new Dictionary<char, int[]>();

        sealed class Display
        {
            internal readonly string Raw, Equation, NumberText;
            internal readonly decimal? Value;

            internal Display(string raw, string equation) {
                Raw = raw;
                Equation = Regex.Replace(Normalize(equation).Trim(), @"\A[\p{L}\p{M}\s:：]+", "");
                var matches = Number.Matches(Normalize(raw));
                if (matches.Count != 1) return;
                NumberText = matches[0].Value;
                decimal number;
                if (decimal.TryParse(NumberText, NumberStyles.Number, CultureInfo.CurrentCulture, out number))
                    Value = number;
            }

            internal bool Same(Display other) { return Raw == other.Raw && Equation == other.Equation; }
        }

        static string Normalize(string text) {
            var normalized = new StringBuilder(text.Length);
            foreach (char ch in text) {
                if (CharUnicodeInfo.GetUnicodeCategory(ch) == UnicodeCategory.Format) continue;
                int digit = CharUnicodeInfo.GetDecimalDigitValue(ch);
                normalized.Append(digit >= 0 ? (char)('0' + digit) : ch == '−' ? '-' : ch);
            }
            return normalized.ToString();
        }

        static bool OfficialCalculator(int pid) {
            var handle = OpenProcess(0x1000, false, pid);
            if (handle == IntPtr.Zero) return false;
            try {
                uint length = 128;
                var name = new StringBuilder((int)length);
                return GetPackageFamilyName(handle, ref length, name) == 0 &&
                    String.Equals(name.ToString(), "Microsoft.WindowsCalculator_8wekyb3d8bbwe", StringComparison.OrdinalIgnoreCase);
            } finally { CloseHandle(handle); }
        }

        CalculatorActions(IntPtr window, Func<bool> cancelled) {
            this.window = window;
            this.cancelled = cancelled;
            GuardForeground();
            root = AutomationElement.FromHandle(window);
            rootId = root.GetRuntimeId();
            var result = Find("CalculatorResults", true);
            appPid = result.Current.ProcessId;
            resultsId = result.GetRuntimeId();
            if (!OfficialCalculator(appPid))
                throw new InvalidOperationException("The display could not be bound to Windows Calculator.");
            CheckButton(Find("percentButton", true));
            Guard();
        }

        void GuardForeground() {
            if (cancelled()) throw new OperationCanceledException();
            if (window == IntPtr.Zero || GetForegroundWindow() != window) throw new InvalidOperationException(Lost);
        }

        void Guard() {
            GuardForeground();
            if (!rootId.SequenceEqual(AutomationElement.FromHandle(window).GetRuntimeId()))
                throw new InvalidOperationException(Lost);
            GuardForeground();
        }

        AutomationElement Find(string id, bool visible) {
            var condition = new PropertyCondition(AutomationElement.AutomationIdProperty, id);
            var matches = root.FindAll(TreeScope.Descendants, visible
                ? (Condition)new AndCondition(condition, new PropertyCondition(AutomationElement.IsOffscreenProperty, false))
                : condition);
            // Standard mode removes the expression node while the keypad
            // is cleared. An operator or result still requires the full equation.
            if (matches.Count == 0 && id == "CalculatorExpression") return null;
            if (matches.Count != 1)
                throw new InvalidOperationException("Calculator needs a single readable Standard keypad and display.");
            return matches[0];
        }

        InvokePattern CheckButton(AutomationElement button) {
            var info = button.Current;
            object pattern;
            if (info.ProcessId != appPid || info.ControlType != ControlType.Button ||
                !info.IsEnabled || info.IsOffscreen ||
                !button.TryGetCurrentPattern(InvokePattern.Pattern, out pattern))
                throw new InvalidOperationException("Calculator's Standard keypad is unavailable.");
            return (InvokePattern)pattern;
        }

        Display Read() {
            Guard();
            var result = Find("CalculatorResults", true);
            var expression = Find("CalculatorExpression", false);
            if (result.Current.ProcessId != appPid || (expression != null && expression.Current.ProcessId != appPid) ||
                !resultsId.SequenceEqual(result.GetRuntimeId()))
                throw new InvalidOperationException(Lost);
            var display = new Display(result.Current.Name, expression == null ? "" : expression.Current.Name);
            GuardForeground();
            return display;
        }

        static string ButtonId(char command) {
            switch (command) {
                case '+': return "plusButton";
                case '-': return "minusButton";
                case '×': return "multiplyButton";
                case '÷': return "divideButton";
                case '=': return "equalButton";
                case 'C': return "clearButton";
                case 'E': return "clearEntryButton";
                default: return "num" + command + "Button";
            }
        }

        void BindCommands(IEnumerable<char> commands) {
            Guard();
            foreach (char command in commands.Distinct()) {
                var button = Find(ButtonId(command), true);
                object pattern;
                if (button.Current.ProcessId != appPid ||
                    button.Current.ControlType != ControlType.Button ||
                    !button.TryGetCurrentPattern(InvokePattern.Pattern, out pattern))
                    throw new InvalidOperationException("Calculator's Standard keypad is unavailable.");
                keypad.Add(command, button.GetRuntimeId());
            }
            Guard();
        }

        Display Press(Display before, char command, Func<Display, bool> expected) {
            Guard();
            string id = ButtonId(command);
            var button = Find(id, true);
            int[] identity = keypad[command];
            if (!identity.SequenceEqual(button.GetRuntimeId()))
                throw new InvalidOperationException(Lost);
            var invoke = CheckButton(button);
            if (!before.Same(Read()) || !identity.SequenceEqual(Find(id, true).GetRuntimeId()))
                throw new InvalidOperationException("Calculator changed before the next press.");
            Guard();
            invoke.Invoke();
            var timer = Stopwatch.StartNew();
            do {
                var after = Read();
                if (!before.Same(after) && expected(after)) return after;
                Thread.Sleep(30);
            } while (timer.ElapsedMilliseconds < 1200);
            throw new InvalidOperationException("Calculator's " + id + " press could not be verified.");
        }

        Display Clear(Display initial) {
            Func<Display, bool> cleared = display => display.Value == 0 && EmptyExpression.IsMatch(display.Equation);
            return cleared(initial) ? initial : Press(initial, 'C', cleared);
        }

        Display Type(Display display, string digits, string equation) {
            int value = 0;
            foreach (char digit in digits) {
                value = value * 10 + digit - '0';
                display = Press(display, digit,
                    next => next.Value == value && next.Equation == equation);
            }
            return display;
        }

        static string Operator(string text) {
            switch (Regex.Replace(text.ToLowerInvariant(), @"\s+", " ")) {
                case "+": case "plus": return "+";
                case "-": case "−": case "minus": return "-";
                case "/": case "÷": case "divided by": return "÷";
                default: return "×";
            }
        }

        static decimal? Calculate(Match parts) {
            var a = decimal.Parse(parts.Groups["a"].Value, CultureInfo.InvariantCulture);
            var b = decimal.Parse(parts.Groups["b"].Value, CultureInfo.InvariantCulture);
            switch (Operator(parts.Groups["op"].Value)) {
                case "+": return a + b;
                case "-": return a - b;
                case "×": return a * b;
                default:
                    if (b == 0) return null;
                    decimal quotient = a / b;
                    // Only dispatch quotients that fit an exact display value.
                    // Rounding the result must not make a repeating decimal pass.
                    decimal exact = Math.Round(quotient, 15);
                    string digits = exact.ToString(CultureInfo.InvariantCulture).Replace(".", "").Trim('0');
                    return exact * b == a && digits.Length <= 16 ? (decimal?)exact : null;
            }
        }

        internal static bool CanParse(string expression) {
            var parts = Binary.Match(expression ?? "");
            return parts.Success && Calculate(parts).HasValue;
        }

        static string CompactEquation(string expression) {
            string canonical = expression.Replace('*', '×').Replace('/', '÷');
            string group = CultureInfo.CurrentCulture.NumberFormat.NumberGroupSeparator;
            if (!String.IsNullOrEmpty(group)) canonical = canonical.Replace(group, "");
            return Regex.Replace(canonical, @"\s+", "");
        }

        Display Compute(Display cleared, Match parts, decimal result) {
            string left = parts.Groups["a"].Value, right = parts.Groups["b"].Value;
            char op = Operator(parts.Groups["op"].Value)[0];
            string prefix = CompactEquation(cleared.Equation);
            var first = left == "0" ? cleared : Type(cleared, left, cleared.Equation);
            var pending = Press(first, op, next => next.Value == first.Value &&
                CompactEquation(next.Equation) == prefix + left + op);
            // Reset the entry when the first digit would otherwise leave the
            // previous operand's display unchanged and make the press unverifiable.
            if (pending.Value == right[0] - '0' && right != "0") {
                string equation = pending.Equation;
                pending = Press(pending, 'E', next => next.Value == 0 && next.Equation == equation);
            }
            var second = left == "0" && right == "0" ? pending : Type(pending, right, pending.Equation);
            return Press(second, '=', next => next.Value == result &&
                CompactEquation(next.Equation) == prefix + left + op + right + "=");
        }

        internal static string Run(IntPtr window, string expression, Func<bool> cancelled) {
            bool unchanged;
            return Run(window,expression,cancelled,out unchanged);
        }

        internal static string Run(IntPtr window, string expression, Func<bool> cancelled, out bool unchanged) {
            bool clearOnly = String.IsNullOrWhiteSpace(expression);
            var parts = Binary.Match(expression ?? "");
            decimal? expected = parts.Success ? Calculate(parts) : null;
            if (!clearOnly && !expected.HasValue)
                throw new InvalidOperationException("Calculator needs two whole numbers and an arithmetic operation with an exact display result.");
            try {
                var calculator = new CalculatorActions(window, cancelled);
                var initial = calculator.Read();
                if (clearOnly) {
                    calculator.BindCommands("C");
                } else {
                    string left = parts.Groups["a"].Value, right = parts.Groups["b"].Value;
                    string commands = "C=" + Operator(parts.Groups["op"].Value) + left + right;
                    if (left.Length == 1 && left[0] == right[0] && right != "0")
                        commands += "E";
                    calculator.BindCommands(commands);
                }
                var cleared = calculator.Clear(initial);
                unchanged = clearOnly && initial.Same(cleared);
                return (clearOnly ? cleared : calculator.Compute(cleared, parts, expected.Value)).NumberText;
            } catch (ElementNotAvailableException) {
                throw new InvalidOperationException(Lost);
            }
        }
    }
}
