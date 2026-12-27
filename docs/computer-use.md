# Computer Use in Flow Voice

## Current contract

The app bundle contains two Rust executables. `flow desktop` owns a single
task or watch over private pipes. `flow-control` is its scoped macOS
controller. The SwiftUI client selects an application, shows the approvals
and supplies voice drafts from stock Hex. It never imports a legacy profile
or runs a checkout supplied by the user. The command-line simulation and
single-press workflow remain available.

| Capability | Behavior | Boundary |
|---|---|---|
| Planning | Offline command sequences, Codex CLI or loopback chat completions with JSON schema. Each model call receives a fresh observation. | Codex and local inference are optional dependencies. No configured external cloud keys are migrated. |
| Review | One expiring token per action or question. Pause discards that prompt. Skipping an app change stops its dependent plan. Replan replaces pending offline commands or adds a user instruction to the model's history. | No automatic approval. The task stops on an uncertain dispatch. |
| Targeting | Pin PID, window ID and app identity. Resolve an enabled control by name or reference, then recheck before dispatch. Show controls briefly numbers accessible targets. | One visible standard window per app. Dialogs and ambiguous windows can block the task. |
| Native actions | AX press, replace a field, type, shortcuts, scroll, move, click, double-click, right-click, drag and app focus. Offline Open supports installed apps, known folders and web URLs. | Undo and Redo send the app's shortcuts. There is no system-wide rollback. Opening a URL or folder ends targeting of that destination until it is explicitly selected. |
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

The Rust implementation replaces the original Flow Voice adapter. It
does not claim feature-for-feature equivalence with the separate legacy
product. The browser-specific automation service, persistent task database,
legacy model registry, voice auto-approval,
continuous listening, and a global action ledger are outside this release.
Web applications can be operated through their visible Mac window.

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
Stock Hex file transcription and live Codex were tested with synthetic
speech. The local planner uses a loopback fixture in CI. No physical
microphone or personal application content is needed by these tests.
Recheck on a freshly authorized Mac before distributing a signed build.
