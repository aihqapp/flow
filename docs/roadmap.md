# Product direction

The three pillars are **Dictation, Ask and Computer Use**. Ship one Flow Voice
app. The earlier companion prototype is superseded. The user chose a
source integration, with a dedicated pull request for each upstream adoption.
There is no runtime dependency on another desktop, PATH link or profile
for speech.

## Decisions

- Base the desktop on [pinned Hex source](../integration/UPSTREAM.md). Build
  a disposable copy with the [identity](../integration/identity.patch),
  [navigation](../integration/desktop.patch) and
  [workspace](../integration/workspace.patch) changes. Keep the snapshot
  byte-identical to the selected upstream inputs. Test every proposed
  update before adoption and keep a rollback path. Flow owns releases.
- Use Hex for speech models, voice input, ordinary dictation, settings and
  indicators. Accept differences in dictation behavior to keep upgrades
  practical. Preserve the upstream Labs and Meetings experience, including
  platform and hardware gates. Flow does not switch these features on.
- Keep Writing styles for recurring output preferences and Transforms for
  one-time rewrites. A future Jira Transform should format text for review.
  The template and any external connection remain undecided.
- Ask should use the selected checkout's instructions, relevant skills,
  tools and conventions. Keep questions separate from implementation
  requests and permission to operate a desktop.
- Lightweight Annotate should offer a marked region with optional speech
  for Ask, Notes or Copy. A narrated clip is a separate, explicit action.
- Computer Use should keep target verification, approval, interruption,
  takeover and recovery independent of the speech engine.

## Delivery status

The [compatibility record](compatibility.md) explains what was tested.
The macOS bundle runs Rune and SwiftUI in one process. The main window
contains the upstream settings, Labs and Meetings and opens a shared
workspace for Ask and Computer Use. Its helpers provide the Rust task
engine and native controller. Voice input always produces a draft
for review. A transcript alone cannot send a question or press a button.

- Ask supports one-off and named Codex conversations. Each turn requires
  explicit trust in the selected project. Flow checks the directory,
  checkout, Git metadata, Codex home and resolved executable path before
  resuming a saved thread. It cannot detect account changes inside the
  same home. Reopening a linked conversation loads the completed questions
  and answers from Codex's local exec session. No new transcript store.
- Computer Use defaults to simulation in the CLI. Desktop Buttons uses
  a pinned app and window, one approval per step and no automatic retry.
  Flow Practice reports count and order. Pause and replan affect pending
  steps only.
- Desktop Flow Tasks uses Rust for local commands, planning, control,
  verification, clarification, approvals and recovery. Choose offline,
  Codex or an OpenAI-compatible loopback model. Native actions start with a selected window. Browser sessions use a fresh Chromium profile. A switch requires opt-in and step approval.
  Numbered controls and local background watches are available. No
  Python manager, original Flow profile or external controller is used.
  [Runtime coverage](computer-use.md) records boundaries and test evidence.
- Speech uses an authenticated local API inside Flow. File transcription runs the same bundled executable with a subcommand.
  Neither command consumes ordinary dictation or meeting events.

- Computer Use includes a private browser session, editable voice drafts
  with continuous listening, and opt-in local task history. Native undo
  spans tasks, with a separate persistence option. Browser undo ends with
  the session. Neither can reverse arbitrary website or app side effects.

## Proposed work

| Next experiment | Completion evidence |
|---|---|
| Physical voice and upgrades | Rehearse a second source adoption and compare both input paths. Verify opt-out, cancellation, busy devices, microphone recovery and rollback. |
| Repo-aware Ask | Verify account changes and recovery after CLI upgrades. Surface unavailable skills explicitly. Test longer conversations and project changes. |
| Computer Use | Broaden coverage beyond a single standard window and verify takeover across more applications. Measure continuous speech separately. |
| Writing | Check per-app style, selection, preview, undo and exactly one landing. Preserve the input on error. |
| Annotate | Verify the reviewed crop reaches only the intended conversation. Measure idle overhead and cancellation before adding clips. |

Notes, global activity history, spoken replies, transfer and sync remain future work.
The local desktop build uses an ad hoc signature. Distribution signing,
installers, Windows UI and release date remain open. The optional driver is built into the bundle. Installing or replacing a system audio driver is a separate user decision.
