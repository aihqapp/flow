# Flow

Flow Voice is a macOS companion for [Hex desktop](https://github.com/anomalyco/hex)
with a SwiftUI window and a Rust core.
Ask questions in a specific Git checkout or supervise a multi-step task. Hex stays installed and updates independently.

| Path | What works today |
|---|---|
| **Dictation** | Keep using Hex's shortcuts, models, settings, Labs and Meetings. Flow requests a separate transcript only when invoked. |
| **Ask** | Ask Codex in a trusted checkout. Reopen the full saved conversation by name. The selected subdirectory, instructions, skills and uncommitted files are available to the agent. |
| **Computer Use** | Use the original Flow planner across apps or review a sequence of named buttons in one window. The CLI keeps its one-press and simulation modes. |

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

Reopen a sidebar conversation to read every completed Flow question and
answer in its local Codex session. Use **First** and **Latest** to jump.
Refresh reloads links and the active thread. If the original session is
missing, changed or unsupported, Flow blocks sending to that conversation
until it can verify the history. One-off questions have no saved link.

**Computer Use → Flow Tasks** runs your original Flow installation's
planner. Select **Choose original Flow** and choose a trusted checkout
with its own `.venv/bin/python`, installed Computer Use components and
an enabled profile. This checkout and its dependencies run as you.
They are separate from the project you select for Ask. The public build
does not ship a copy of that engine.

1. Finish any active task in the original app. Record or type the whole
   goal, review it, and choose **Trust & start task**.
2. Follow progress, answer questions and approve or skip proposed batches
   by hand. Skipping a batch lets the planner continue.
3. Use **Replan** while running or **Pause** to give new instructions
   before resuming. **Stop task** ends the run. Check the result in the app.

Tasks can read screen content, send it to the configured model and act
across apps. Some actions can run as soon as you start. A batch can
include several actions. Use a disposable workspace for testing. The
original app still handles model settings, persistent watchers, numbered
overlays and window locks. A new task starts a fresh engine session.

**Computer Use → Buttons** needs a trusted `flow-noca-ctrl` executable
with macOS Accessibility permission. Click **Connect controller** and
check the path before connecting.

1. Open Flow Practice and leave it visible.
2. Click **Record**, say “Click Blue, then click Green,” and finish.
3. Select **Review steps**. Check the app, window and button before each
   **Approve once**. Expect two presses in that order.
4. Try **Pause & edit** to replace the remaining steps or resume unchanged.
   Stop discards pending steps. Try up to 12 presses, including repeats
   like “Press Blue twice.” Use **Choose app** for another single-window
   target with uniquely named buttons.

Use ⇧⌘R to record a new draft. Escape cancels a pending operation.
Stopping cannot undo an action. Flow Voice remembers the last project and
the suggested original Flow folder in macOS preferences. Choosing a
folder alone never starts a task.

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
- In Buttons mode the native helper runs with your permissions. Flow reads window metadata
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
