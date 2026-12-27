# Flow

Flow Voice is one macOS app for dictation, meetings, repository-aware Ask and
reviewed Computer Use. Its Rust desktop comes from a verified
[Hex source snapshot](integration/UPSTREAM.md). You install only Flow Voice.
Flow owns its settings, data, permissions and updates.

| Path | What works today |
|---|---|
| **Dictation** | Choose your speech model and shortcuts in Flow. Labs and Meetings use the same built-in desktop. |
| **Ask** | Ask Codex in a trusted checkout. Reopen the full saved conversation by name. The selected subdirectory, instructions, skills and uncommitted files are available to the agent. |
| **Computer Use** | Use the bundled Rust runtime offline, with Codex, or with a local model. Review each step in the selected window. The CLI keeps its one-press and simulation modes. |

This is an early integration trial. The [project map](docs/roadmap.md)
distinguishes the implemented commands from planned features.

## Use Flow Voice on macOS

Open **Flow Voice.app** on macOS 15 or later. Choose a model and grant
microphone and dictation permissions during setup. Open **Ask** or
**Computer Use** from the sidebar or menu bar. Each opens in the main
window. Use the same sidebar to switch back to **General** or **Meetings**. No separate
Hex app, CLI or original Flow installation is required. If another dictation
app uses the same shortcut, quit it or choose a different shortcut.

**Ask** needs a signed-in Codex CLI. Choose a trusted Git project or a
folder inside it. Click **Record**, speak, then click **Finish recording**.
Edit the transcript and click **Send to Codex**. Each send authorizes
Codex to read the selected project's files and instructions. Ask another
question to continue the thread. Select the pencil icon for a new one.

Open **Conversations** and select a saved thread to read every completed Flow question and
answer in its local Codex session. Use **First** and **Latest** to jump.
Refresh reloads links and the active thread. If the original session is
missing, changed or unsupported, Flow blocks sending to that conversation
until it can verify the history. One-off questions have no saved link.

### Dictation and writing

- **Pin** puts dictation into a specific editable field on macOS. Place
  the cursor in a supported field, hold the dictation shortcut and hover
  over the Liquid Glass recording bar. Press the pin beside Lock. Green
  means the current and following dictations go there. Press again to
  unpin. The menu bar also works with a hidden, classic or notch indicator. A field must allow selected-text insertion
  through Accessibility and have an empty selection. On refusal, recover the
  words with **Paste last**. A pin lasts until unpinned or the app quits.
- **Writing styles** offers the four built-in [Hex](https://github.com/anomalyco/hex)
  formats. Choose a fallback under **Global**. Turn on the Modes editor,
  add a mode, choose an app and pick its **Dictation style**. Select **Use
  global** to remove the override. Turning the global Lab off suspends
  all style overrides. Open **Output** to inspect active processing.
- **Transforms** previews a one-time change. Highlight text in a supported
  editable field and choose **Transform selection** in the menu bar. You
  can also paste or dictate text directly. Choose Lowercase, No final
  period, Bullets or Jira draft. Copy the result or use **Replace selection**
  for the original selection within two minutes. Leaving the pane removes
  the replacement option. **Cancel** discards the draft. Jira draft treats the first line as a summary and the next as a
  description. It makes no network request and creates no issue.
  **Custom prompt** lets you write instructions, name them and choose
  **Save prompt**. **Jira preset** is an editable starting point.
  **Preview with Codex** sends the text and instructions to the signed-in
  Codex CLI in an isolated request. Review the result before replacing
  anything. Editing either input invalidates that preview.
- **Scratchpad** holds up to five local drafts. Type or dictate, switch
  tabs, copy or open a draft in Transforms. Changes save after two seconds
  and on leaving the pane. Closing a nonempty draft asks before deletion.
- **History** uses Hex’s retention controls and playback. **Playback setup**
  opens **Keep recordings** in Labs. New profiles start with **Keep
  recordings** and **History actions** on. Existing choices and later
  opt-outs are preserved. Only entries saved with audio have **Play**.
  **Open in Transforms** leaves the original entry intact.

### Sync settings with Google

Open **General → Settings sync with Google → Sign in with Google**. Sign in
on the first Mac and wait for a successful sync. Use the same Google
account and desktop OAuth project on the other Mac. A build without a
configured client shows **Choose desktop client**. Select a Desktop OAuth
client JSON from a project with Drive API access. Never commit this file.

After sign-in, **Finish setting up this Mac** checks Microphone, Accessibility
and the speech model. Use the buttons to review local Labs, screen access,
Ask, Computer Use and Meetings. Reopen the Google sheet or choose
**Check again** to refresh. Opening a Lab leaves its switch unchanged.

Flow checks for local edits every few seconds and for remote changes about
once a minute while running. **Sync now** checks immediately. The sheet
can stay closed. A first sign-in uses the account's saved values for
matching preferences and uploads other portable entries from this Mac.
Later concurrent edits to the same item require a choice in the sheet.

The [portable settings schema](desktop/SettingsSync.swift) includes
writing styles, app modes and their vocabulary, saved Transform prompts,
supported shortcuts, interface choices and eligible Labs. Review recording,
OCR, microphone and capture choices on each Mac. See the
[sync guide](docs/settings-sync.md) for scope, conflict handling and tests.

### Computer Use

Flow Voice includes its Rust task runner and controller. No separate Flow
installation, checkout, Python environment, or model is needed for offline
commands. Grant macOS Accessibility access when requested. The optional
window capture feature also needs Screen Recording access.

1. Choose **Computer Use → Flow Tasks → Open practice window**.
2. Record “Click Blue, then click Green” or type it. Review the draft,
   window and sharing settings. Start the task, then approve each step.
3. Verify that Practice shows two presses in order. Try **Set Note to hello**.
   **Show controls** lists named controls and briefly numbers them on screen.
4. Pause to change the remaining steps. Replan during execution, reply to a
   clarification by voice or text, or skip a step. Skipping a destination
   stops its dependent steps. Stop ends a task and
   cannot reverse an action already sent. **Undo last** and **Redo** review a
   reversible Mac window action, even across tasks. A plain “Undo” sends
   the selected app's Undo shortcut.

**Listen continuously** turns speech into editable drafts and follow-ups.
Say “pause listening” or use **Stop mic**. Saying “approve” never approves
an action. **Task tools → Task history** lets you opt into local storage, search and
reuse a goal as a draft. Saving undo values across restarts is a separate
opt-in. See [limits and retention](docs/computer-use.md).

Select **Browser** to try “Open https://example.org, then read page”.
Use a supported Chromium browser and public pages. Every session uses a
temporary profile. Browser undo is available only within that session.
**Finish** closes the temporary windows. Remote changes can survive.

**Planner** starts in Offline mode. Use Click, Press, Type, Set, Scroll,
Wait for, Read window and Focus. Separate actions with “then”. Use
“Click at 40 80” for window-relative coordinates. Background watches check
for a phrase or a change locally while the app is running. Watches only
notify. Each selected app needs a single visible standard window.

Choose **Codex CLI** for open-ended goals or **Local model** with a
`port/model` such as `1234/my-model`. The local endpoint must support
OpenAI-compatible chat completions with JSON schema output at 127.0.0.1.
Model planning shares the goal, replies, action history and content of the
chosen window. Screenshots and app switching are separate opt-ins.
Enabling app switching also shares available app names with a selected
model. Offline commands can then open an installed app, a standard folder
or an HTTP(S) URL after approval. Check each proposed action before
approving, especially when an app displays third-party instructions.

**Buttons** is a shorter workflow for up to 12 named presses in the same
window. Try “Press Blue twice”, then use **Pause & edit** to replace the
remaining steps. Press ⇧⌘R to dictate a new draft.

## Build the Mac app

Install stable Rust, Git, CMake, Python 3 and recent Xcode or Apple Command
Line Tools. Run `desktop/build.sh`. The first build fetches the locked Rust
and native dependencies. Full Xcode enables
Apple Intelligence on supported systems. The Command Line Tools build
uses the existing unavailable-framework fallback.

The first build creates a private development signing identity on this Mac.
Later builds reuse it for the app and its helpers. Keep the
[local signing folder](docs/compatibility.md#local-updates-and-macos-permissions)
across rebuilds. Moving from an ad hoc build can require one more grant
of Microphone and Accessibility.

The build checks the source pin and signature and tests the embedded
desktop with a disposable profile. To update, quit Flow Voice and replace
the existing copy with `target/Flow Voice.app` in the same location.
Open that copy and [check permissions](docs/compatibility.md#local-updates-and-macos-permissions).

## Optional CLI

Use the bundled helper for command-line access. For a development binary,
point it at the same running app as below. Typed inputs work without voice.

```sh
git clone https://github.com/aihqapp/flow.git
cd flow
cargo build --locked
desktop/build.sh
open "target/Flow Voice.app"
export FLOW_ENGINE_PATH="$PWD/target/Flow Voice.app/Contents/MacOS/FlowVoice"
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

An actual press uses the bundled controller with macOS Accessibility
permission. Try the [disposable window test](docs/compatibility.md#live-checks)
first. Set `TARGET_PID` to the process ID of a test app with one standard
window and a harmless Blue button.

```sh
CONTROLLER="$PWD/target/debug/flow-control"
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

`--audio` uses Flow's built-in transcription engine. `--text` skips speech.
A typed Ask goes straight to Codex. Avoid sensitive command-line arguments,
which may appear in shell history or process listings.

## Data and permissions

- `doctor` checks the local desktop and CLI without recording. Live capture
  uses the app's authenticated loopback interface. The helper checks that
  the running process belongs to this installation. Flow stores speech
  data under `~/Library/Application Support/aihqapp/flow/engine`.
  Review dictation and meeting retention in settings before recording.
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
- Flow Tasks checks for protected windows and fields before sharing the
  selected window. Sensitive data can still be present, especially in images.
  Use Offline for private tasks. Between approval and dispatch, Flow checks
  aggregate hardware event counts for manual intervention. It does not
  record keys. See [runtime coverage](docs/computer-use.md).
- In Buttons mode the bundled controller runs with your permissions. Flow reads window metadata
  and an Accessibility outline for targeting. This path requests no
  screenshots and sends no window contents to Ask.
- Flow shows transcripts and answers in the terminal. Temporary Ask files
  are removed on normal completion. A fresh confirmation code guards
  against queued input. It does not authenticate the person at the terminal.

## Development

Run `scripts/setup-git` once in a new clone with Node.js installed. It sets
fast-forward-only pulls, stale remote ref pruning and simple pushes with
upstream tracking. Git can reuse conflict resolutions and leaves them
unstaged for review. The script also installs the [aih-extensions commit gate](.githooks/commit-gate.mjs)
in the local Git hooks directory. For an existing hook manager, call
`node .githooks/commit-gate.mjs "$1"` in its commit-msg hook and propagate
failures. The project copy adds Rust and Swift checks to the upstream
hook. Keep the native cases when updating it. Fix flagged changes.
The gate supports `[floor-ok: reason]` for
deliberate test or checker changes and `.floorignore` for path exclusions.
Keep any exception visible for review.

See [local code navigation](docs/agents/code-intelligence.md) for small
symbol and caller queries, and [release readiness](docs/release.md) for
the checks that run on each platform.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# On macOS
desktop/test.sh
desktop/build.sh
desktop/tests/rebuild.sh
```

The default suite uses fixtures and a loopback test server. For real
Flow Voice, Codex and controller trials using synthetic speech, follow the
[compatibility procedure](docs/compatibility.md). Current platform code
uses Unix process groups and file identities. Windows support is pending.
