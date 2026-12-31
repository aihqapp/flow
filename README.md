# Flow

Flow Voice is one macOS app for dictation, meetings, repository-aware Ask and
reviewed Computer Use. Its Rust desktop comes from a verified
[Hex source snapshot](integration/UPSTREAM.md). You install only Flow Voice.
Flow owns its settings, data, permissions and updates.

| Path | What works today |
|---|---|
| **Dictation** | Choose your speech model and shortcuts in Flow. Labs and Meetings use the same built-in desktop. |
| **Ask** | Ask your selected CLI in a trusted checkout. Reopen a conversation, hear the answer and dictate a follow-up. The selected subdirectory, instructions, skills and uncommitted files are available to the agent. |
| **Computer Use** | Use the bundled Rust runtime offline, with the selected CLI, or with a local model. Review each step in the selected window. The CLI keeps its one-press and simulation modes. |

This is an early integration trial. The [project map](docs/roadmap.md)
distinguishes the implemented commands from planned features.

## Use Flow Voice on macOS

Open **Flow Voice.app** on macOS 15 or later. Choose a model and grant
microphone and dictation permissions during setup. No separate Hex app,
CLI or original Flow installation is required. If another dictation app
uses the same shortcut, quit it or choose a different shortcut.

Choose **Ask** (⌘1) or **Computer Use** (⌘2) in the sidebar or menu bar.
Turn on **Labs → Compact sidebar** to put both icons below **Search** and
move **Labs** and **What's new** beside the Flow Voice version. Hover over
a colored icon to see what it does and any keyboard shortcut. Hover over
the version to see the full number. Turn the Lab off to restore the full rows.
This choice stays on this Mac.

### Choose your AI provider

**General → AI provider** shows your current CLI, model and reasoning effort
when available. Click the row to change them, or open the picker in Ask or Transforms.
Flow checks for Codex, Claude Code, OpenCode, Kiro CLI, Kimi Code and
Antigravity. Click an installed CLI to save the default for this Mac.
The green dot means the executable is installed. Sign in through the CLI.
Use the refresh arrow on its row after installing a CLI or changing models.
Refreshing Kiro CLI, OpenCode or Antigravity requests its model list and
may contact that provider. Opening the picker uses local information only.

Flow keeps Codex as the starting choice for existing workflows. It never
switches to another CLI when the selection is unavailable. The selected
CLI supplies its default model unless you select an override for that row.
Choose **CLI default** in each menu to follow the CLI again. These choices
stay on this Mac and leave the CLI's own settings unchanged. Kimi Code uses
its session default. Ask uses the selected CLI's own configuration, including
tool access and permissions. A model or effort you select in General applies
to that CLI's requests from Flow.

- **Ask** shares a question and potentially project files with the selected
  CLI. Choose a trusted Git project. Type your question or use the microphone
  (⇧⌘R), then review the draft and the CLI named on the Send button.
  If its permissions allow, the CLI can run commands and edit files.
  While you wait, Ask shows elapsed time and activity reported by the CLI.
  The completed count groups successful actions by type, such as commands,
  reads, searches and agent calls. It counts each identified action once.
  A command can inspect several files. If the CLI reports no verifiable
  completions, Ask shows the current stage and timer alone. Hover over
  the action count beside a new answer to see its breakdown. Timing and
  counts belong to the open conversation and aren't saved in transcripts.
  Cancel keeps your draft. If the request fails, **Retry** sends the same
  question to the same destination. Editing the draft clears Retry.
  Ask stops after three minutes without recognized activity or ten minutes
  in total. It never retries automatically.
- **New chat** starts with the default CLI. Codex saves its own sessions
  and handles image attachments. For other CLIs, check **Save chat on
  this Mac** before sending the first question to keep a conversation.
  Otherwise each question stands alone.
- **Labs → Default CLI for rewrites and meeting notes** lets enabled AI
  dictation rewrites, Rewrite by voice and provider-backed meeting notes
  send text to the selected CLI automatically. Review the settings in
  Writing styles and Meetings first. Turning the Lab off returns these
  routes to OpenCode. Local writing styles, Off and On this Mac keep their
  existing behavior. Direct OpenCode sessions still require OpenCode.
- CLI choice and this Lab stay on this Mac. They are excluded from Google
  Sync. Each CLI has its own permissions, tools and history settings.
  Use only a CLI you trust with the content you give it.

### Continue a conversation in Ask

Open **Conversations** to search this project's chats by first question,
date or CLI. Pick a chat to read its completed turns and ask a follow-up.
**First** and **Latest** jump between turns. **Refresh** checks the saved
links again. One-off questions have no saved link.

**Read aloud** plays one answer. In **General → Reply voice**, choose
**System default**, an installed Apple voice, or **Kanti Tiny · English**.
Select a voice and click **Preview** to hear the same sample in each voice.
Click **Stop** or switch voices to end playback. **Done** saves your choice.
**Cancel** or Escape keeps your previous voice.

Flow starts with the system default and uses it if an Apple voice becomes
unavailable. The choice stays on this Mac and applies to the next spoken
reply in Ask or desktop conversation. Dictation is unchanged.

[Kanti Tiny](desktop/kanti/README.md) speaks English offline with one
bundled voice. Flow trims leading quiet while keeping a short lead-in.
Kanti estimates word positions for playback controls and echo handling.

The **Voice chat** menu also offers **Read new answers aloud** for
automatic playback without recording. Flow skips code blocks and reads
tables row by row. **Copy answer** keeps the original Markdown. The player highlights the text being
read. Use **Pause**, **Resume** or **Repeat sentence** to control playback.
**Reply** pauses and opens the mic.

For earlier playback, turn on **Voice chat → Stream spoken replies**.
Use it with **Read new answers aloud** or standard **Voice chat**. It
starts off and works with both Apple voices and Kanti Tiny. You may hear
part of an answer before the CLI revises it or reports an error. **Stop
reading** stops the voice and lets the request finish. **Cancel** stops
both. The follow-up mic waits for the completed answer and playback.

Flow reads plain text as Kiro CLI, Kimi Code or OpenCode deliver answer
chunks. Codex needs an explicitly labelled final answer. Unlabelled
Codex messages, Claude, Antigravity, hands-free, Grill me and annotated
questions wait for the complete answer. Short replies and complex
formatting may also wait. Only completed answers enter chat history.
Streaming does not change the pause detector.

While dictating a reply, try “Continue”, “Repeat the last sentence” or
“Stop reading”. These English commands control the player locally.
Other speech becomes a draft you can edit before sending.

Choose **Voice chat → Start voice chat** to ask a series of questions.
Speak, pause, review the draft and press **Send**. If you already have a
draft, review and send it first. Normally the mic opens after playback.
When **Checking speech · Mic on** appears, you can keep talking. If a noise
triggered the check, Flow keeps the same recording open. A quiet mic stops
after 15 seconds. Standard Voice chat limits a recording to 90 seconds.

To talk over an answer, enable **Labs → Output → Hands-free conversation**
and choose **Voice chat → Start hands-free** in Ask. If prompted, select
**Save chat on this Mac** first. A draft already in the composer waits
for **Send**. When you see **Mic on**, speak normally. Flow pauses to hear
you and automatically sends your question to the CLI shown in Ask.
Nearby voices can also be sent. The CLI can act with its usual permissions.

While the preview is visible, keep talking to add more or press **Esc**
to keep the draft and end hands-free. Flow waits about 1.2 seconds after
transcription, or 2.5 seconds for some unfinished phrases. Say “Stop
reading” to end the session. The mic stays off while the CLI works.
Each take is limited to 40 seconds. If local speech detection or Mac voice
processing is unavailable, review your draft and press **Send**.

Switching apps ends hands-free, even while the CLI works. In standard
Voice chat you can switch apps while the CLI works and return before
the answer arrives. Leaving during playback or recording stops Voice chat.
Stop playback, end voice chat, switch chats or leave Ask to stop the loop.
Opening a saved chat never starts playback or recording.

Codex conversations use the original local session. Other saved chats
store up to 12 MiB each on this Mac. Each follow-up includes up to 64 KiB
of recent complete exchanges for the original CLI. Select that CLI again
if you changed your default. If the executable changed or the latest
exchange exceeds the limit, start a new chat.

To remove a chat, open **Conversations**, click its trash icon and confirm
**Delete from Flow**. This also discards that chat's unsent draft. For Codex,
Flow removes the link and leaves the original session in Codex. For other
CLIs, Flow deletes its local transcript. The CLI may keep its own history.

### Explore an idea with Grill me

Turn on **Labs → Output → Grill me** on this Mac. In **Ask**, choose a
project, then click **Grill me** above the conversation. Start a new chat
to use your current default CLI. If you see **Save chat on this Mac**,
select it first so the CLI can receive your earlier answers.

Describe your idea and press **Send**. Flow asks your CLI to check the
project, ask one question and recommend an answer. Open **Why?** for the
reason. Choose a suggestion, type or dictate your own reply, then review
it before sending. In **Voice chat**, Flow reads the question and
recommendation, then listens. In hands-free, spoken interview answers
also send automatically. You can also answer a plain-text question
if your CLI leaves out the choices.

- Switch **Answer** to **Clarification** to ask about the question without
  recording a decision.
- **Revisit** loads a previous answer into the draft. Sending the change
  reopens later decisions. The earlier turns stay in the transcript.
- **Wrap up** prepares a request for a plan. Press **Send** to review
  decisions, open questions, risks and tests. Voice chat ends with the
  plan. At any point you can type or say what you want the CLI to do,
  including asking it to implement a change.
- Click **Grill me** again to return to ordinary questions. Reopening an
  unfinished interview restores the decisions without turning on the mic.

### Home

**Home** shows the dictation shortcut and recent dictations grouped by local
day. Open a row in **History** or use Search to find an older entry. The summary
shows lifetime and today's words and estimated time saved. Flow subtracts
recording time from the time it would take to type those words at your
configured speed (40 words per minute by default).

The first count uses available History and, when enabled, **Dictation stats**.
Expired data absent from both is unavailable. Lifetime totals survive clearing
History and the Labs counter's 400-day limit. Turning History off pauses new
dictation counts. [Google sync](docs/settings-sync.md) combines totals from
linked Macs. History previews and recordings stay local.

Hover over a time estimate to see the typing speed. The
[one-time import](docs/settings-sync.md#previous-flow-totals) adds old Flow
words and speech time to lifetime totals only.

For an optional microphone or model comparison, open **Labs → Voice accuracy**
and choose **Start reading test**. Review five English sentences and save
the result to compare it with your next reading. The score only describes
that reading. It does not train the speech model.

[Home preview with sample data](docs/flow-home-preview.png)

### Dictation and writing

- **Labs → Dictation → Continuous dictation** is off by default on each Mac.
  Enable double-tap for your shortcut, place the cursor in a text field and
  double-tap. Pause between thoughts to insert each phrase while Flow keeps
  listening. Streaming models also show a preview. Tap again to finish.
  Cancelling leaves text already inserted in the document.
  Moving the cursor or editing can pause insertion. Check the field before
  using **Paste last**. With **Return to app**, switching apps holds the
  remaining words until Stop. **Pin** can keep writing in the background.
  A regular hold, Toggle and the bar's Lock button keep their usual behavior.
  Modes that rewrite a whole thought still finish at Stop.
- **Labs → Return to app** brings the app where you started dictating
  back to the front before an ordinary paste. It tracks the app, so it
  cannot distinguish two windows of the same app.
- **Pin** targets one editor on macOS and takes priority over **Return
  to app**. The other window can stay in front.
  Place the caret in an editable field with no selection, hold the dictation
  shortcut and click Pin beside Lock on the Liquid Glass recording bar.
  Hover over Pin to see the app and window. The menu bar works with a hidden,
  classic or notch indicator. Click again to unpin. Pins expire on quit.
  Start with an empty chat box. For browsers that ignore selected-text
  insertion, Flow can fill a blank composer and continue its own unchanged
  draft. It checks the field and web document before writing. If delivery
  fails, check the editor and **History** before trying **Paste last**.
  Flow never submits the message or redirects a failed pin to another app.
- **Annotate** offers a reviewed **Flow Ask · Codex draft** in the floating
  session list and in the editor's **Send to…** menu. Choose your project
  and chat in Ask, attach the image, then review before sending. OpenCode
  session selection still sends directly. **Paste** targets the current field.
  See [destinations and limits](docs/annotate-routing.md).
- [**Writing styles**](docs/flow-writing-preview.png) uses the built-in [Hex](https://github.com/anomalyco/hex)
  formatter. Turn on **Default style** to compare Polished, Casual, Notes
  and Verbatim on the same sentence. Enable **App and website rules** to
  choose a different style for an app or exact hostname. **Use default**
  restores inheritance. Disabling Dictation style in Labs suspends overrides.
- [**Output**](docs/flow-output-preview.png) previews the selected rule on typed text. It shows local
  formatting and indicates skipped steps. Under **Advanced**, enter the
  result you want and copy the example and setup instructions for review.
  Copying leaves your settings unchanged.
- [**Transforms**](docs/flow-transforms-preview.png) previews one-time changes. Paste or dictate text, or use
  **Transform selection** in the menu bar. Choose a quick format or a
  rewrite card. **Make a list** and **Jira draft** start locally. Local Jira
  uses the first line as a summary, the second as a description and remaining
  lines as bullets. Neither option posts a ticket.
- The preview button names the CLI that will receive your text and
  instructions. You can edit a preset and save it under **Custom prompt**.
  Changing the text or instructions invalidates the preview. Copy the result
  or choose **Replace selection** while the original selection is still valid
  (up to two minutes). Leaving the pane removes the replacement option.
- **Scratchpad** holds up to five local drafts. Type or dictate, switch
  tabs, copy or open a draft in Transforms. Changes save after two seconds
  and on leaving the pane. Closing a nonempty draft asks before deletion.
- **History** uses Hex’s retention controls and playback. **Playback setup**
  opens **Keep recordings** in Labs. New profiles start with **Keep
  recordings** and **History actions** on. Existing choices and later
  opt-outs are preserved. Only entries saved with audio have **Play**.
  **Open in Transforms** leaves the original entry intact.

### Appearance, notifications and Google sync

Use the sun or moon in the upper right of any pane to switch themes. To
follow macOS again, choose **Labs → Appearance → System**. Use the bell
to check for permission, dictation or sign-in problems.

Open the account control beside the bell and choose **Sign in with Google**. Sign in
on the first Mac and wait for a successful sync. Use the same Google
account and desktop OAuth project on the other Mac. A build without a
configured client shows **Choose desktop client**. Select a Desktop OAuth
client JSON from a project with Drive API access. Never commit this file.

Your Google photo appears beside the bell and in the account sheet when
available. Flow keeps a small copy on this Mac for offline use and removes
it when you sign out. You can still use the account control without a photo.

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
supported shortcuts, interface choices and eligible Labs. Sync also carries
Home usage totals and the latest saved accuracy score. Review recording,
OCR, microphone and capture choices on each Mac. See the
[sync guide](docs/settings-sync.md) for scope, conflict handling and tests.

### Computer Use

Flow Voice includes its Rust task runner and controller. No separate Flow
installation, checkout, Python environment, or model is needed for offline
commands. Grant macOS Accessibility access when requested. The optional
window capture feature also needs Screen Recording access.

In the [personal build](docs/computer-use.md#internal-plan-build), choose
**Computer Use → Start on desktop**. Keep the Computer Use pane open.
Type in the floating bar or turn on its microphone and speak. Pause briefly
when you finish. Click the floating mark to type again. The square ends the
session and turns off listening.

Try “Open Calculator”. With an app in front, ask “Point to” followed by a
visible control name. A temporary arrow can identify a verified native
target. Routine commands run without plan approval. Only critical effects
require action approval. Sharing with a planner is separate. Flow uses
existing text-sharing permission for the selected app and provider or
asks before sharing. It can ask which control you mean or stop if it
cannot verify the target.

**Task tools → AI settings** chooses the default CLI, a local server, an API
provider or offline operation. **Task tools → Reviewed task editor** keeps
the manual draft and review controls available. The personal build uses
the same plan engine throughout and has no Classic fallback.

#### Standard build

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

Choose **Default CLI** for open-ended goals or **Local model** with a
`port/model` such as `1234/my-model`. The local endpoint must support
OpenAI-compatible chat completions with JSON schema output at 127.0.0.1.
Model planning shares the goal, replies, action history and content of the
chosen window. Screenshots and app switching are separate opt-ins. Among the CLI planners, only Codex accepts screenshots.
Enabling app switching also shares available app names with a selected
model. Offline commands can then open an installed app, a standard folder
or an HTTP(S) URL after approval. Check each proposed action before
approving, especially when an app displays third-party instructions.

**Buttons** is a shorter workflow for up to 12 named presses in the same
window. Try “Press Blue twice”, then use **Pause & edit** to replace the
remaining steps. Press ⇧⌘R to dictate a new draft.

## Build the Mac app

Install stable Rust, Git, CMake, Python 3 and recent Xcode or Apple Command
Line Tools. Run `desktop/build.sh` for the standard app. For the personal
build, use `FLOW_COMPUTER_PLANS=1 desktop/build.sh` on every rebuild.
The first build fetches the locked Rust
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
A typed Ask goes straight to the selected CLI. Named threads require Codex. Avoid sensitive command-line arguments,
which may appear in shell history or process listings.

## Data and permissions

- `doctor` checks the local desktop and CLI without recording. Live capture
  uses the app's authenticated loopback interface. The helper checks that
  the running process belongs to this installation. Flow stores speech
  data under `~/Library/Application Support/aihqapp/flow/engine`.
  Review dictation and meeting retention in settings before recording.
- CLI requests may be stored by the provider, including one-off questions
  and previews. In every Ask chat, including Grill me, the CLI's own
  permissions apply. Check them before sharing a project. Project
  instructions and configured tools can influence what the CLI does.
  Flow runs the CLI noninteractively and never grants approvals for you.
  A request that needs interactive approval may stop. Cancel cannot undo
  completed actions and Retry can repeat them.
- Background rewrites, previews and Computer Use planning have separate
  controls. Use local formatting or offline planning for private work.
- One-off Codex Ask runs use ephemeral mode. Named runs let Codex store
  conversation content. Flow stores the name, thread ID, workspace and
  provider metadata in `~/Library/Application Support/aihqapp/flow` on
  macOS. To override, set `FLOW_DATA_DIR` to an absolute, private directory
  outside your repo (mode `0700`). The resolved CLI path and Codex home
  are checked on resume. Use separate Codex homes for separate accounts.
  A sign-in change within the same home is undetectable to Flow.
- **Save chat on this Mac** stores question and answer text in the same
  private data directory. Google Sync excludes these chats. Flow checks
  the CLI executable and project on each follow-up. A different account
  in the same CLI may receive past messages if you change logins.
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
integration/test.sh
desktop/build.sh
desktop/tests/rebuild.sh
```

For the internal [Computer Use plan build](docs/computer-use-results.md),
run the following additional checks on macOS. The flag must match across the
Swift interface, task helper and controller. Omit it for the released path.

```sh
cargo clippy --locked --all-targets --features computer-plans -- -D warnings
cargo test --locked --features computer-plans
python3 scripts/plan-acceptance.py
python3 scripts/plan-browser-benchmark.py --paired-only --runs 1000
FLOW_COMPUTER_PLANS=1 desktop/test.sh
FLOW_COMPUTER_PLANS=1 integration/test.sh
FLOW_COMPUTER_PLANS=1 desktop/build.sh
desktop/tests/rebuild.sh
```

The acceptance runner includes the isolated JavaScript guards. The paired
browser check builds a release helper offline, uses a simulated browser
and runs 1,000 trials per setting and sequence length. Run it without other
builds competing for CPU time. It fails on an incorrect result, a changed
command sequence or an increase of 5% or more in median or p95 time from
approval to verified completion. It does not time OCR, rendering or people.

The default suite uses fixtures and a loopback test server. For real
Flow Voice, Codex and controller trials using synthetic speech, follow the
[compatibility procedure](docs/compatibility.md). Current platform code
uses Unix process groups and file identities. Windows support is pending.
