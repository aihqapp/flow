using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;

namespace Flow
{
    public sealed partial class ComputerPane
    {
        void AskWindowImage()
        {
            if (!Apps || !VisibleSession() || stage != Stage.Idle || recording != null) return;
            var window = windows.SelectedItem as DesktopWindow;
            if (window == null) { status.Text = "Add a window first."; return; }
            string question = input.Text.Trim();
            if (question.Length == 0)
                question = "Explain what this window shows and how its visible elements relate.";
            if (NativeControls.Sensitive(question)) {
                status.Text = "Use a short question without sensitive information.";
                return;
            }
            handsFree.IsChecked = false;
            Silence();
            ReviewDesktop("Switch to " + window.Description + " and capture its client area locally? " +
                "Only choose a read-only window without private data. Review the image before sharing.\n\n" + question,
                "Capture preview", delegate {
                    OnWindow(window, active => WindowVision.Snapshot(window.Handle, active),
                        png => ReviewImage(window, question, png));
                });
        }

        void ReviewImage(DesktopWindow window, string question, byte[] png)
        {
            BitmapFrame frame;
            try {
                using (var stream = new MemoryStream(png, false))
                    frame = BitmapFrame.Create(stream, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            } catch (Exception) { DesktopEnd("Cannot display the image. Nothing shared."); return; }
            ReviewDesktop("Share this still of " + window.Description + " and this question once with Codex? " +
                "Check the entire image for private data. May use provider quota. No actions will run.\n\n" + question,
                "Share with Codex", delegate {
                    if (!window.Valid()) { DesktopEnd(Lost); return; }
                    SendImage(question, png);
                });
            var preview = new Image { Source = frame, MaxWidth = 200, MaxHeight = 108,
                ToolTip = new Image { Source = frame, MaxWidth = SystemParameters.WorkArea.Width * 0.85,
                    MaxHeight = SystemParameters.WorkArea.Height * 0.85 } };
            ToolTipService.SetInitialShowDelay(preview, 50);
            ToolTipService.SetShowDuration(preview, 30000);
            decisions.Children.Insert(0, preview);
        }

        void SendImage(string question, byte[] png)
        {
            int stamp = ++turn;
            Change(Stage.Working, "Asking Codex about the reviewed image…");
            response.Clear();
            helper = Bridge.Run(new { op = "visual", question, png = Convert.ToBase64String(png), share = true },
                item => {
                    if (turn != stamp || !VisibleSession()) return;
                    bool ok = Bridge.Text(item, "event") == "visual";
                    Reset(ok ? "Codex · Interpretation of one still" : "Visual question failed");
                    response.Text = ok ? Bridge.Text(item, "text") :
                        "Check the Codex provider selection, sign-in, authentication link permissions and image support.";
                    response.ScrollToHome();
                }, error => {
                    if (turn == stamp) Reset(error ?? "No visual reply received.");
                });
        }
    }
}
