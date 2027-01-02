using System;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;

namespace Flow
{
    public sealed partial class ComputerPane
    {
        void IsolatedAccount()
        {
            if (!Apps || !VisibleSession() || stage != Stage.Idle || recording != null) return;
            handsFree.IsChecked = false;
            Silence();
            ReviewDesktop("Flow uses your existing Codex CLI login by default. Choose Discard to keep your current setup. " +
                "An optional separate account for visual questions, plans and rewrites opens your browser and uses the Windows credential store. " +
                "Your normal CLI and Ask account stay unchanged.", "Sign in separately", delegate { ChangeAccount("login"); });
            int stamp = generation;
            decisions.Children.Add(Kit.Btn("Sign out", delegate {
                if (generation != stamp || !VisibleSession() || stage != Stage.Review) return;
                ReviewDesktop("Sign out of the separate Codex account for isolated tasks and restore the original authentication method?",
                    "Confirm sign out", delegate { ChangeAccount("logout"); });
            }));
        }

        void ChangeAccount(string action)
        {
            int stamp = ++turn;
            Change(Stage.Working, action == "login" ? "Finish signing in through your browser…" : "Signing out…");
            response.Clear();
            helper = Bridge.Run(new { op = "isolatedlogin", action, confirm = true }, item => {
                if (turn != stamp || !VisibleSession()) return;
                bool ok = Bridge.Text(item, "event") == "isolatedlogin" && Bridge.Text(item, "action") == action;
                Reset(ok ? (action == "login" ? "Separate Codex login enabled" : "Separate Codex login removed") :
                    "Account change unconfirmed. Check Codex, Windows credential storage and browser access.");
            }, error => { if (turn == stamp) Reset(error ?? "Account change unconfirmed."); });
        }

        void AskWindowImage()
        {
            CaptureImage(false);
        }

        void CaptureImage(bool planning)
        {
            if (!Apps || !VisibleSession() || stage != Stage.Idle || recording != null) return;
            var window = windows.SelectedItem as DesktopWindow;
            if (window == null) { status.Text = "Add a window first."; return; }
            string question = input.Text.Trim();
            if (planning && question.Length == 0) {
                status.Text = "Enter a task for this window. Use numbers for other selected windows.";
                return;
            }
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
                        png => ReviewImage(window, question, png, planning));
                });
        }

        void ReviewImage(DesktopWindow window, string question, byte[] png, bool planning)
        {
            BitmapFrame frame;
            try {
                using (var stream = new MemoryStream(png, false))
                    frame = BitmapFrame.Create(stream, BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
            } catch (Exception) { DesktopEnd("Cannot display the image. Nothing shared."); return; }
            string review = planning ? "Share this numbered still and task once with Codex to propose steps? Review the plan before anything runs."
                : "Share this still and question once with Codex? No actions will run.";
            ReviewDesktop(review + "\n" + window.Description +
                "\nCheck the entire image for private data. May use provider quota.\n\n" + question,
                planning ? "Share for planning" : "Share with Codex", delegate {
                    if (!window.Valid()) { DesktopEnd(Lost); return; }
                    if (planning) RequestWorkflow(question, window, png);
                    else SendImage(question, png);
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
                        "Check the Codex provider selection, CLI connection and image support.";
                    response.ScrollToHome();
                }, error => {
                    if (turn == stamp) Reset(error ?? "No visual reply received.");
                });
        }
    }
}
