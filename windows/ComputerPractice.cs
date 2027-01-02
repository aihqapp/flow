using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace Flow
{
    internal sealed class ComputerPractice : Form
    {
        const int ButtonStyle = 0x50010000; // WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON
        const int FirstButton = 100;
        static readonly string[] names = { "Blue", "Green", "Reset" };
        readonly Font counter = new Font("Segoe UI", 46, FontStyle.Bold, GraphicsUnit.Pixel);
        readonly Font label = new Font("Segoe UI", 14, FontStyle.Regular, GraphicsUnit.Pixel);
        int presses;
        readonly int[] totals = new int[2];
        string last;

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        static extern IntPtr CreateWindowEx(int exStyle, string className, string name, int style,
            int x, int y, int width, int height, IntPtr parent, IntPtr id, IntPtr instance, IntPtr param);

        internal ComputerPractice()
        {
            Text = "Flow Practice";
            ClientSize = new Size(360, 256);
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Color.FromArgb(249, 248, 253);
            AccessibleDescription = "Button presses: 0";
        }

        internal static int Run()
        {
            Application.EnableVisualStyles();
            using (var window = new ComputerPractice()) Application.Run(window);
            return 0;
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            for (int index = 0; index < names.Length; index++) {
                // Match the standard push buttons accepted by the reviewed Windows controller.
                IntPtr button = CreateWindowEx(0, "Button", names[index], ButtonStyle, 46 + index * 92, 147,
                    84, 34, Handle, (IntPtr)(FirstButton + index), IntPtr.Zero, IntPtr.Zero);
                if (button == IntPtr.Zero) throw new InvalidOperationException("Could not create the practice buttons.");
            }
        }

        protected override void WndProc(ref Message message)
        {
            if (message.Msg == 0x0111 && message.LParam != IntPtr.Zero) { // WM_COMMAND
                long command = message.WParam.ToInt64();
                long index = (command & 0xFFFF) - FirstButton;
                if ((command >> 16) == 0 && index >= 0 && index < names.Length) {
                    if (index == 2) Array.Clear(totals, 0, totals.Length);
                    else totals[index]++;
                    last = index == 2 ? null : names[index];
                    presses = index == 2 ? 0 : presses + 1;
                    AccessibleDescription = "Button presses: " + presses + ". Blue: " + totals[0] + ". Green: " + totals[1];
                    Invalidate();
                    return;
                }
            }
            base.WndProc(ref message);
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            using (var align = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
            using (var muted = new SolidBrush(Color.FromArgb(97, 95, 110)))
            using (var ink = new SolidBrush(Color.FromArgb(34, 33, 44))) {
                e.Graphics.DrawString("Button presses", label, muted, new RectangleF(0, 22, ClientSize.Width, 24), align);
                e.Graphics.DrawString(presses.ToString(), counter, ink, new RectangleF(0, 47, ClientSize.Width, 68), align);
                for (int i = 0; i < totals.Length; i++)
                    e.Graphics.DrawString(totals[i].ToString(), label, ink, new RectangleF(46 + i * 92, 119, 84, 24), align);
                e.Graphics.DrawString(last == null ? "Try Blue, then Green" : "Last pressed: " + last,
                    label, muted, new RectangleF(0, 202, ClientSize.Width, 28), align);
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing) { counter.Dispose(); label.Dispose(); }
            base.Dispose(disposing);
        }
    }
}
