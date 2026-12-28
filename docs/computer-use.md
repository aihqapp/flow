# Computer Use in Flow Voice

## Current contract

Two Rust helpers ship with the desktop. `flow desktop` owns a single
task or watch over private pipes. `flow-control` is its scoped macOS
controller. The SwiftUI client selects an application, shows the approvals
and supplies drafts from Flow’s speech engine. It never imports a legacy profile
or runs a checkout supplied by the user. The command-line simulation and
single-press workflow remain available.

| Capability | Behavior | Boundary |
|---|---|---|
| Planning | Offline command sequences, the selected CLI or loopback chat completions with JSON schema. Each model call receives a fresh observation. | CLI and local inference are optional. Only Codex and compatible local models accept screenshots. No configured external cloud keys are migrated. |
| Review | One expiring token per action or question. Pause discards that prompt. Skipping an app change stops its dependent plan. Replan replaces pending offline commands or adds a user instruction to the model's history. | No automatic approval. The task stops on an uncertain dispatch. |
| Targeting | Pin PID, window ID and app identity. Resolve an enabled control by name or reference, then recheck before dispatch. Show controls briefly numbers accessible targets. | One visible standard window per app. Dialogs and ambiguous windows can block the task. |
| Native actions | AX press, replace a field, type, shortcuts, scroll, move, click, double-click, right-click, drag and app focus. Offline Open supports installed apps, known folders and web URLs. | Plain Undo and Redo send the app's shortcuts. See **Mac window actions** below. There is no system-wide rollback. Opening a URL or folder ends targeting of that destination until it is explicitly selected. |
| Observation | Use the selected window's Accessibility data. Optional vision uses one ScreenCaptureKit window image. Privacy Shield blocks known sensitive apps and window titles. Protected fields and detected credentials are excluded. Incomplete control lists block dispatch and capture. | The checks cannot detect every secret, hidden URL or image-only detail. Only share an appropriate target. |
| Verification | Inspect the window after dispatch. The log distinguishes field-value verification, visible changes and unverified effects. | A window change alone cannot prove that a business operation succeeded. Model conclusions are identified as planner reports. |
| Watches | A task can wait for a control. Independent local watches notify on a phrase or changed text and stop on cancellation, app exit or lost target. | No remote model, autonomous action or persistent background daemon. |

### Operational limits

A task has up to 32 steps, a five-minute decision timeout and a 30-minute
lifetime. A separate watch lasts only as long as the desktop session.
Model calls have deadlines. Stopping discards pending responses and
terminates owned processes. An HTTP request already received by a local
model may continue on its server. Escape and Stop do not undo actions.

Between approval and dispatch, Flow compares macOS hardware input counts
without reading key values. Intervening clicks, pointer movement, scrolling
or keystrokes can pause the task or stop a dispatch. Recheck the target
before resuming. This narrow check does not monitor the desktop continuously
or interrupt a key or mouse sequence once it has begun.

## Additional operations

**Browser** opens a separate temporary Chromium profile over inherited pipes.
Try open, read page or selection, find, extract tables or links, show
controls, click, fill, select, press Enter, scroll, wait, tabs, back,
forward and reload. Use public content. The planner can see page text,
URLs, titles and controls. Editable values and selection reads stay local.
Only top-level controls are supported. Downloads are disabled. Use Undo last
or Redo within the session for supported changes. Finish removes the
profile and undo state. Remote effects can remain.

**Task history** is off by default. Store up to 1,000 tasks on this Mac for
7, 30 or 90 days. Search, read the event timeline, reuse an eligible goal
as a draft, delete one, or clear the list. Interrupted tasks never resume
on their own. Expiration runs on new tasks or history access. Goal filtering
is heuristic. Turning history off retains past entries until deletion or expiry.

**Mac window actions** track up to 25 reversible actions. Undo last and
Redo require a fresh review of the original app and window. Verified edits
also check the field and value. Focus, inverse scrolling and supported
shortcut pairs are best effort. Skip an inverse that no longer makes sense.
Browser actions have their own controls. Remember undo across restarts is
off by default and stores actual field values and window details locally
when enabled. Clearing the associated task removes its saved undo.
Both persistence switches must stay on to keep the saved ledger.

**Listen continuously** uses the voice level stream and an end-of-speech
pause. End turn finishes manually. Stop mic releases the recording.
“Pause task” and “stop” can interrupt execution. Other phrases create
editable drafts for explicit submission. Approval always requires a
separate decision. Test with an unlocked Mac and the correct input device.

## Verification

Follow [live checks](compatibility.md#live-checks). The default suite
uses disposable fixtures. The real Mac checks use only windows created
for testing. They cover app-scoped targeting and a stale reference, secure
fields, capture, cancellation, replan, a concurrent watch and live approvals.
A second disposable app reports focus, shortcut, typing, movement, clicks,
drag and scroll events. An app launch test checks the returned process ID
against the process that opened. Takeover uses a simulated change in the
hardware counts. Live physical intervention, URL and folder opening and
operation of unrelated third-party apps remain unverified.
Bundled file transcription and live Codex were tested with synthetic
speech. The local planner uses a loopback fixture in CI. No physical
microphone or personal application content is needed by these tests.
Recheck on a freshly authorized Mac before distributing a signed build.
