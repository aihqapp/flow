# Flow

Flow Voice is a macOS companion for [Hex desktop](https://github.com/anomalyco/hex)
with a SwiftUI window and a Rust core.
Ask questions in a specific Git checkout or review a single Computer Use
action. Hex stays installed and updates independently.

| Path | What works today |
|---|---|
| **Dictation** | Keep using Hex's shortcuts, models, settings, Labs and Meetings. Flow requests a separate transcript only when invoked. |
| **Ask** | Ask Codex in a trusted checkout. Continue an existing conversation by name. The selected subdirectory, instructions, skills and uncommitted files are available to the agent. |
| **Computer Use** | Select an app or open Flow Practice. Approve one named button press through your existing macOS controller. The CLI also offers a simulation. |

This is an early integration trial. The [project map](docs/roadmap.md)
distinguishes the implemented commands from planned features.

## Use Flow Voice on macOS

Open **Flow Voice.app** on macOS 14 or later. Keep Hex running with a
speech model installed and microphone permission enabled. No terminal is
needed to use a built app. Hex continues to handle ordinary dictation.

**Ask** needs a signed-in Codex CLI. Choose a trusted Git project or a
folder inside it. Click **Record**, speak, then click **Finish recording**.
Edit the transcript and click **Send to Codex**. Each send authorizes
Codex to read the selected project's files and instructions. Ask another
question to continue the thread. Select the pencil icon for a new one.

**Computer Use** needs an existing trusted `flow-noca-ctrl` executable
with macOS Accessibility permission. Select **Connect controller**, check
the suggested path or browse for the executable, then click **Connect**.
This permission is separate from Hex's microphone access.

1. Open the practice window and leave it visible.
2. Click **Record**, say “Click the blue button,” then click **Finish recording**.
3. Click **Review action**. Check that the target is Flow Practice and
   the button is Blue. Cancel to make no change, or click **Approve once**
   to increase the counter by one.
4. To try another app, select **Choose app**. Use an app with one standard
   window and a harmless, uniquely named button.

Use ⇧⌘R to start or finish recording. Escape cancels a pending operation.
Stopping after dispatch cannot undo a press. The window also accepts text.
Flow Voice remembers the last selected project path in macOS preferences.
The sidebar resumes named Codex threads. Older messages stay with Codex.
Only the current session's messages are displayed.

## Build the Mac app

With stable Rust, Git and the Swift command-line tools installed, run
`desktop/build.sh`. Open `target/Flow Voice.app` or copy it into your
Applications folder. This is an ad hoc signed local build. Hex, Codex
and the external controller are supplied separately. The bundled Rust
process looks for tools on the absolute PATH entries and in the usual
Homebrew locations.

## Optional CLI

Install stable Rust, Git and Hex desktop with a downloaded speech model.
Start Hex and put its matching `hex` CLI on your PATH. Ask also requires
an authenticated `codex` CLI. See [tested versions](docs/compatibility.md).

```sh
git clone https://github.com/aihqapp/flow.git
cd flow
cargo build --locked
./target/debug/flow doctor
```

### Ask about this checkout

Read the project first. Only pass `--trust-repo` for a directory whose
files and instructions you trust. Select a subproject with `--repo path/to/project`.

```sh
./target/debug/flow ask --repo . --trust-repo --conversation review --voice
./target/debug/flow ask --repo . --trust-repo --conversation review --text "Which tests cover that?"
./target/debug/flow conversations --repo .
```

Try asking “Where does Flow prevent a second click?” Press Enter to finish.
Review the transcript and type `send` followed by the displayed code.
Anything else cancels. Omit `--conversation` for a one-off question.

A name has 1–64 lowercase letters, digits, hyphens or underscores and begins
with a letter or digit. Use the same checkout and subdirectory for follow-ups.
Names are unique per Flow data directory. One named turn can run at a time.
Switching Git branches within the checkout keeps the conversation, so
choose a fresh name when you want a separate context.

```sh
./target/debug/flow conversations --repo . --forget review
```

Forgetting removes the local link. **Codex retains its own session.** A new
question with a forgotten name starts a new thread.

### Try Computer Use

```sh
./target/debug/flow computer --voice
```

Say “Click the blue button.” Press Enter, check the target and type
`approve` followed by the fresh code. The simulated click count should be
one. The simulation only understands this command.

**An actual press requires a trusted external `flow-noca-ctrl` executable**
with macOS Accessibility permission. This repo does not distribute it.
Try the [disposable window test](docs/compatibility.md#live-checks) first.
Set `CONTROLLER` to the helper's absolute path and `TARGET_PID` to the
process ID of a test app with one standard window and a harmless Blue button.

```sh
./target/debug/flow doctor --controller "$CONTROLLER"
./target/debug/flow computer --controller "$CONTROLLER" --pid "$TARGET_PID" --text "Press Blue"
```

Check the app name, PID, window number and button before approving. Flow
matches a single enabled Accessibility button by name, ignoring ASCII case.
Use `Press NAME`, `Click NAME` or `Click the NAME button`. Short ASCII
labels only. A changed target, multiple windows or an incomplete outline
can block the press. There is no coordinate fallback or automatic retry.
Ctrl+C can stop a pending action. Once sent, a press may have taken effect
even if confirmation was interrupted. Check the app before trying again.

### Other inputs

Pick exactly one of `--voice`, `--audio` or `--text`. Live capture ends
after 90 seconds. Type `cancel` and press Enter while recording to cancel.

```sh
./target/debug/flow computer --audio /path/to/command.wav
./target/debug/flow ask --repo . --trust-repo --text "How is Hex capture cancelled?"
```

`--audio` uses Hex's file transcription command. `--text` skips speech.
A typed Ask goes straight to Codex. Avoid sensitive command-line arguments,
which may appear in shell history or process listings.

## Data and permissions

- `doctor` checks the local desktop and CLI without recording. Live capture
  uses Hex's authenticated loopback interface. Flow never edits Hex settings
  or reads its history or meeting transcripts. Check Hex's own retention
  settings before recording.
- Ask sends the question and potentially relevant files to the configured
  Codex provider. It requests a read-only CLI run with approvals, web
  search, apps, plugins and hooks disabled. Project instructions and skills
  still matter. This does not limit every read to the selected folder or
  guarantee provider-side deletion.
- One-off Ask runs use Codex's ephemeral mode. Named runs let Codex store
  conversation content. Flow stores the name, thread ID, workspace and
  provider metadata in `~/Library/Application Support/aihqapp/flow` on
  macOS. To override, set `FLOW_DATA_DIR` to an absolute, private directory
  outside your repo (mode `0700`). The resolved CLI path and Codex home
  are checked on resume. Use separate Codex homes for separate accounts.
  A sign-in change within the same home is undetectable to Flow.
- The native helper runs with your permissions. Flow reads window metadata
  and an Accessibility outline for targeting. This path requests no
  screenshots and sends no window contents to Ask.
- Flow shows transcripts and answers in the terminal. Temporary Ask files
  are removed on normal completion. A fresh confirmation code guards
  against queued input. It does not authenticate the person at the terminal.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# On macOS
desktop/test.sh
desktop/build.sh
```

The default suite uses fixtures and a loopback test server. For real
Hex, Codex and controller trials using synthetic speech, follow the
[compatibility procedure](docs/compatibility.md). Current platform code
uses Unix process groups and file identities. Windows support is pending.
