# Product direction

The three pillars are **Dictation, Ask and Computer Use**. Ship one Flow Voice
app. The earlier companion prototype is superseded. The user chose a
source integration, with a dedicated pull request for each upstream adoption.
There is no runtime dependency on another desktop, PATH link or profile
for speech.

## Decisions

- Base the desktop on [pinned Hex source](../integration/UPSTREAM.md). Build
  a disposable copy with the [identity](../integration/identity.patch),
  [navigation](../integration/desktop.patch),
  [workspace](../integration/workspace.patch) and
  [recording](../integration/recording.patch) changes. Keep the snapshot
  byte-identical to the selected upstream inputs. Test every proposed
  update before adoption and keep a rollback path. Flow owns releases.
- Use Hex for speech models, voice input, ordinary dictation, settings and
  indicators. Accept differences in dictation behavior to keep upgrades
  practical. Preserve the upstream Labs and Meetings experience, including
  platform and hardware gates. Flow changes the initial defaults only for
  Keep recordings and History actions. Existing preferences and retention
  remain under user control.
- Keep Writing styles for recurring output preferences and Transforms for
  one-time rewrites. Jira drafts are for review. The current line-based
  format stays local. Jira also serves as an editable prompt example.
  No external Jira connection is planned in this step.
- Ask uses the selected checkout's instructions, relevant skills, tools
  and conventions. All Ask conversations follow the selected CLI's own
  permissions, including requests to implement changes. Computer Use
  keeps its separate desktop controls.
- Keep Home's recent text local. Retain cumulative usage beyond History
  expiration and sync numeric totals and the latest saved accuracy result
  with the linked Google account. Enable the reading test per Mac in Labs.
- Offer **Compact sidebar** in Labs. Pair Ask and Computer Use below
  Search and place Labs and What's new beside the Flow Voice version at
  the bottom. Preserve accessible names, keyboard shortcuts and the
  option to use full rows.
- Lightweight Annotate should offer a marked region with optional speech
  for Ask, Notes or Copy. A narrated clip is a separate, explicit action.
- Ship the desktop conversation and reviewed task editor together on every
  build. Make Pin available on the default recording bar without requiring
  the Liquid Glass Lab. Keep the menu bar action for every indicator style.
- Computer Use should keep target verification, approval, interruption,
  takeover and recovery independent of the speech engine.

## Delivery status

The [compatibility record](compatibility.md) explains what was tested.
The main window hosts Ask and Computer Use in Rune’s native view slot.
The shared sidebar stays visible across these panes, settings, Labs and
Meetings. The former second workspace window is superseded. Flow Practice
is a separate, opt-in test target. Helpers provide the Rust task engine
and native controller. By default, voice input produces a draft for
review. Ask hands-free and the Computer Use desktop conversation
are explicitly started sessions that accept speech automatically. Each has
its own microphone lifetime and interruption rules.

- Every pane has an appearance switch, a bell for current issues and
  access to the existing Google sync sheet. The switch uses Labs → Appearance.
  Show the linked account's Google photo in both the header and account
  sheet when available. Keep the thumbnail local and clear it at sign-out.
- **General → AI provider** shows the per-Mac CLI selection for new Ask
  questions, Transforms and the CLI planner. Use the CLI's own model until
  the user chooses an override. Keep model and reasoning effort preferences
  local to each CLI and Mac. Keep offline planning and local formatting available.
- The optional **Default CLI for rewrites and meeting notes** Lab switches
  provider-backed rewrites and summaries to this CLI. The choice stays
  local. Direct session integrations keep their original protocols.
- Ask supports one-off questions and named Codex conversations. Each turn requires
  explicit trust in the selected project. Flow checks the directory,
  checkout, Git metadata, Codex home and resolved executable path before
  resuming a saved thread. It cannot detect account changes inside the
  same home. Reopening a linked conversation loads the completed questions
  and answers from Codex's local exec session. For other CLIs, desktop
  Ask offers opt-in local chats and sends recent completed exchanges to
  the original CLI with each question. Chats stay on this Mac. Deleting
  a conversation removes its draft and either the local transcript or
  the link to the original Codex session.
- Ask formats Markdown from all supported CLIs. Read aloud plays one
  answer with pause, resume and replay. Voice chat keeps listening through
  noise checks. Review each draft before Send. Leaving the chat or pane
  ends the loop. On macOS, users can preview and choose an Apple voice
  or Kanti Tiny and opt into streaming supported replies. The
  [voice benchmark record](voice-benchmarks.md) explains why the
  experimental pause detectors stayed out of the app.
- **Hands-free conversation** is an optional Mac Lab. Starting it in Ask
  lets speech interrupt playback and sends spoken questions automatically
  after a brief preview. Further speech extends the question. Cancel keeps
  the draft. Leaving Flow disarms the session. Standard Voice chat,
  annotations and typed drafts still require Send.
- **Grill me** is an optional Mac Lab in Ask. The selected CLI checks
  project facts and recommends an answer to one question at a time.
  Each chat keeps its own decision history. Revisit replaces one decision
  and reopens later choices on Send. Wrap up requests a plan for review.
  Typed and spoken messages can also ask for other work at any time.
- Computer Use defaults to simulation in the CLI. Desktop Buttons uses
  a pinned app and window and follows the reviewed editor’s approval mode.
  Flow Practice reports count and order. Pause and replan affect pending
  steps only.
- Computer Use tries local commands first. It offers
  the default CLI when a proposal is needed and asks before sharing.
  Save a loopback model or an HTTPS API provider in **Task tools → AI settings**
  or keep AI off. This choice applies only to Computer Use on this Mac.
- The reviewed task editor uses Rust for planning, control, verification,
  clarification, approvals and recovery. Native actions start with a selected
  window. Browser sessions use a fresh Chromium profile. Switching windows in
  the reviewed editor requires opt-in and step approval.
  Numbered controls and local background watches are available. No
  Python manager, original Flow profile or external controller is used.
  [Runtime coverage](computer-use.md) records boundaries and test evidence.
- Speech uses an authenticated local API inside Flow. File transcription runs the same bundled executable with a subcommand.
  Neither command consumes ordinary dictation or meeting events.

- Computer Use includes a private browser session, editable voice drafts
  with continuous listening, and opt-in local task history. Native undo
  spans tasks, with a separate persistence option. Browser undo ends with
  the session. Neither can reverse arbitrary website or app side effects.

### Computer Use in the desktop app

Read [ADR 0002](adr/0002-floating-conversation.md) for the floating
conversation decisions and implementation plan, then resume at the
[current checkpoint](skydive.md#current-checkpoint).
The 30 December test carried synthesized speech through follow-up actions,
verified results and audio playback in real apps. The physical microphone,
takeover, provider-dependent goals and a matched manual comparison remain
open. Keep the missed arrow and interrupted utterance in the evaluation.

The user chose one build with a floating mark and status pill. The
[desktop conversation](computer-use.md#desktop-conversation)
must handle routine requests without approval. Only a step that poses a
critical risk should require approval. It must stay
interruptible across corrections, leave the underlying app usable and
place temporary guidance on the verified target.

The [earlier measurements](computer-use-results.md) cover the reviewed
editor and disposable fixtures. They do not establish the live performance
of the desktop conversation.

The floating conversation resolves supported actions locally, including
named pointer movement, selection, window sizing and visible value changes.
It rechecks a reference against the current window before acting. A
plan in the reviewed editor can span verified panel changes and exact, pre-reviewed
same-origin destinations. Unseen destinations need review. It supports
separately reviewed window changes, a masked planning layout, same-document
browser resume, private drafts, confirmed single-field submissions and a
guarded drag in compatible vector and bitmap editors. A read can use a
locally reviewed single-tab route or ask for a compact navigation plan.
The earlier plan and individual review modes remain available in the
reviewed editor. Both workflows use the plan engine without a Classic fallback.

General application coverage, first-use recognition time and comparison
with manual work remain open.

### Computer Use follow-up work

The user deferred these improvements to future updates.

- Reduce cold recognition startup and AI planning time further.
- Improve browser completion rates with takeover detection active. Count
  interruptions separately and include them in the total attempts.
- Extend drawing to opaque canvases in arbitrary apps without hardcoding
  flows or weakening accuracy. Require evidence of the tool and its effect
  before input and verify the entire result afterward.

After changes, rerun all [27 acceptance groups](computer-use-acceptance.md)
and the live Codex tests in disposable native and browser windows. Compare
clicking, drawing and settings reads with the [recorded baseline](computer-use-results.md).
Include planning and visual verification time, separate cold and warm
starts, and report wrong actions, false successes and stops.

## Feature ownership and remaining differences

| User experience | Reused or added | Remaining limits |
|---|---|---|
| Home | The first pane shows a greeting, shortcut, local History previews and lifetime and daily usage. Google sync combines each Mac’s counters. Time saved uses the Dictation stats typing speed. | First use counts available History and the enabled Labs ledger. An explicit lifetime import can preserve old Flow counters. History off pauses new counts. |
| Voice accuracy | The optional Lab hosts a five-sentence reading test and displays the previous saved result. Save the score to include it in Google sync. | English prompts. The score describes the latest completed test. Test text and audio stay out of History. |
| Dictation recovery | This experimental macOS Lab retries quiet or empty dictations locally before ordinary paste with Parakeet Unified English. It starts off on each Mac. | Recovery covers recordings up to 15 seconds and may return partial text. It skips continuous sessions, print and API requests, and dictation with automatic Send enabled. |
| Continuous dictation | A local, default-off macOS Lab inserts final phrases on pauses after a double-tap. Live text previews are temporary. Stop finishes the remaining words and uses one History entry when enabled. | Requires a verifiable editor. Cancel leaves inserted words in place. A draft or caret change suspends insertion. Whole-thought processing, website rules awaiting context and a busy output queue can defer delivery until Stop. |
| Annotate | The floating session list and the editor offer [review in Flow Ask](annotate-routing.md). The draft carries a still or sampled contact sheet and optional words. Project, conversation and Send remain explicit. | Ask supports its own Codex conversations. OpenCode sessions are direct sends through the existing router. Paste still targets the current field. Computer Use planner selection does not redirect messages. |
| Dictation destination | Pin remembers a particular macOS Accessibility editor and window. It appears beside Lock on the default recording bar with Liquid Glass off or on. Use the menu bar for hidden, classic or notch indicators. Hover shows the original destination. Failed pinned inserts keep Paste last and respect History and audio preferences. Labs → Return to app brings back the starting app for unpinned dictation. | Pin takes priority and leaves focus alone. Supported text fields only. No terminal fallback, automatic Send or restoration of a pin after quit. Pin is independent of a Computer Use target. |
| Writing styles | Hex Dictation style supplies Polished, Casual, Notes and Verbatim. Flow shows sample cards and edits existing app and website modes. Unset rules inherit Default. Output previews the selected local rules and identifies skipped steps. | No import of original Flow style profiles or custom style library. Provider-backed rewrites can require setup. |
| Transforms | Flow supplies selection capture, preview, Copy, guarded replacement and the History handoff. Lowercase and No final period reuse Hex built-ins. Lists and Jira start locally. Editable rewrite cards and named prompts use an explicit preview with the selected CLI. | Selection uses accessible editable fields and up to 48 KiB of UTF-8. No Jira submission or global prompt shortcut palette. |
| Dictation history | Hex supplies retained text, Play, Transcribe again and optional History actions. Flow enables recording and actions for new profiles, with Playback setup and Open in Transforms. | Text retention and audio retention are distinct. Playback needs a saved recording. Ask conversations and task history remain separate. |
| Scratchpad | Up to five local draft tabs with autosave, Copy and Open in Transforms. | Plain text. Compact view, rich formatting and an archive remain open. |
| Settings transfer | The [Google sync sheet](settings-sync.md) links an account. Eligible Labs, writing styles, prompts and supported preferences merge at sign-in and in the background. | Requires a configured Google desktop client. The Finish setting up this Mac checklist detects missing local prerequisites and opens the related settings. Three profiles on one Mac verified app style and prompt changes and deletions through live Drive. Testing with two physical Macs remains open. |
| Attribution | Labs and What's new credit Hex and link to its source. What's new explains the split and credits the copyright holder. The app ships the upstream license and notices. | This feed describes bundled Hex highlights. A separate Flow release feed is future work. |
| Workspace | Ask and Computer Use mount in the same native slot. The Conversations and Task tools popovers replace the second sidebar. | Switching panes stops continuous listening and cancels active controls. A submitted question can finish in the background. Closing the window releases the workspace and unsaved drafts. |

## Proposed work

| Next experiment | Completion evidence |
|---|---|
| Physical voice and upgrades | Rehearse a second source adoption and compare both input paths. Verify opt-out, cancellation, busy devices, microphone recovery and rollback. |
| Repo-aware Ask | Verify account changes and recovery after CLI upgrades. Surface unavailable skills explicitly. Test longer conversations and project changes. |
| [Computer Use plans](adr/0001-computer-use-plans.md) | Compare correct completion time with manual work. Test one plan approval, local verification, sensitive actions and takeover across applications and windows. Measure [on-device targeting for sparse controls](adr/0001-computer-use-plans.md#local-visual-grounding) separately from ordinary controls and continuous speech. |
| Writing | Check per-app style, selection, preview, undo and exactly one landing. Preserve the input on error. |
| Annotate | Verify live delivery to a dedicated project and chat before expanding provider support. Measure idle overhead and cancellation before adding clips. |

Scratchpad follows the tabbed, autosaving workflow in [Wispr’s guide](https://docs.wisprflow.ai/articles/9618237082-Using-the-Scratchpad-to-save-and-edit-notes).
The prompt workflow was informed by [Wispr Transforms](https://docs.wisprflow.ai/articles/8068950331-how-to-use-transforms-beta).
Global activity history remains future work. Google sync supersedes the earlier manual-only backup decision. Keep the sync schema explicit when adopting new Hex settings.
For Annotate, prioritize a still image with optional markup, voice and a reviewed
handoff to an agent or documentation. Keep video a separate explicit action.
Local rebuilds reuse a [per-user development certificate](compatibility.md#local-updates-and-macos-permissions).
Distribution signing, installers, Windows UI and release date remain open.
The optional driver is built into the bundle. Installing or replacing a system audio driver is a separate user decision.
