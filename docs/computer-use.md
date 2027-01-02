# Computer Use in Flow Voice

## Getting started

The [Mac build](../README.md#build-the-mac-app) includes the desktop
conversation and reviewed task editor. Both use the same plan engine.
Flow stops or asks for clarification when it cannot understand a task or
verify an effect. It never falls back to Classic.

### Desktop conversation

1. Select **Computer Use → Start on desktop**. Leave the pane open and
   bring your work forward. The floating control follows you. Drag the mark
   to move it. Typing works with the microphone off.
2. Turn on the microphone once to keep talking. Say “Open Calculator” or
   name another installed app. Pause at the end of each request. Click the
   mark to reopen **Talk or type**. Click the stop square or say “Stop Flow”
   to end the session.
3. In a visible native window, try “Point to” followed by the label of a
   control. The arrow is temporary and click-through. “Show me again”
   requests a fresh lookup in the same window. “Click it” uses the
   last unambiguous control after checking its identity again. If it
   changed, name the control again. Arrow coordinates never authorize input.
   Ask “What did you do?” to hear recent verified effects.
4. To resize an ordinary resizable window, say “Maximize this window”.
   To move the pointer without clicking, say “Move the pointer to” and
   name a visible control. For a read-only check, ask whether a visible
   switch is on. The app must expose enough information to verify the
   result. Flow explains when it cannot confirm the change.

The floating pill shows the current action, elapsed time and step count
when available. The green check means Flow verified the result. A purple
pointer appears beside supported controls while Flow can confirm their
location. It lets your clicks pass through. A request to point shows
the name of the control. Turning on Reduce Motion removes the glide.
The stop square remains available throughout.

You can refer to a visible keypad result with “Clear that”. After a
verified calculation, focus a blank local document and ask Flow to
write down the earlier answer. If the session contains different results,
specify the number yourself.

Speaking over a reply interrupts playback. Keep speaking to give a
correction. If the words are too short or sound like the reply, Flow
may ask you to repeat them. Cancel discards pending work. Pause keeps
it available to resume.

For a demonstration, explicitly ask for screenshots or a video.
Flow needs Screen Recording access. It checks the window before and after
capture, then saves the pixels of the verified control with its guidance.
It excludes the rest of the document, other windows, the cursor and audio.
Look in Pictures for screenshots or Movies for a silent video and any
accompanying screenshots. If screening fails, guidance can remain available
without saving any files.

Speaking or typing during work revokes pending input. “Pause task” leaves
the turn paused. A correction can replace outstanding work after cleanup.
If the app changes during an implicit spoken request, bring the intended
window forward and repeat it. An explicit address such as “In Calculator,
point to …” must identify exactly one running app. An explicit launch
followed by “then” and a supported action can continue only after checking
the opened process, foreground window and intervening input.

Flow does not ask you to approve a plan in this conversation. The local
engine binds each routine step to current evidence and checks its effect.
Use the on-screen confirmation for a critical effect. Saying “yes”
cannot grant permission. Ambiguity requires clarification. If the effect
is uncertain, check the app before continuing. Existing sharing settings
still govern which information a planner may receive. The arrow
requires a verified native location and unobscured window. Private browser
coordinates cannot be used to draw a desktop arrow.

### Reviewed task editor

For explicit draft review, choose **Task tools → Reviewed
task editor**. Speak or type, check the draft and select **Review task**.
Use **Back to desktop** in Task tools to return to the floating control.

### When Flow uses AI

Flow checks for a local command first. If a proposal is needed, it offers
the default CLI selected in General. Choose **Share for planning** only
after checking the destination and proposed disclosure. It covers a plan
and at most one text-only revision in the same scope. Flow executes and
checks actions locally. The reviewed editor shows an additional review.

Change this once in **Task tools → AI settings**. Save **Default CLI**,
**Local model** (port and model on 127.0.0.1), **API key** (HTTPS hostname,
model ID and key), or **Keep AI off**. Both server options need an
OpenAI-compatible `/v1/chat/completions` endpoint with strict JSON schema
support. A local server could forward requests. API planning uses text only.
Flow stores keys by host in macOS Keychain. Leave the key blank to reuse a
saved one for that host. Use **Remove saved key** to delete it. The choice
applies to Computer Use on this Mac. It leaves Ask and Transforms unchanged.

An unavailable provider never sends a request to another service. Exact
commands can still work. Button commands only use local resolution. Replaying
a task keeps the current AI choice and renews all reviews.

### Review and verification

In the reviewed task editor, **Approve plan** covers the listed routine actions
for this task. Turn on **Approve each action** for one decision per input in
the same engine. Flow remembers the choice on this Mac. A mode
change pauses pending work. A sensitive operation needs a decision about
its actual effect. A question, spoken response or planner reply never
approves input. **Use local vision** is a per-task choice. A control
without adequate evidence requires manual action. **Sent to app** means
an input was acknowledged. Only **Verified** confirms the stated result.

**Checking a setting** uses the named switch and its current state. For
example, ask “Is Sync within Work enabled?” or “Tell me whether Sync is on.”
When the only available native panel has one selectable tab, Flow can
offer to look there. A newly discovered subpanel needs its own review.
With several possible routes, Flow can ask to share the goal and eligible controls with
the selected planner. A read never turns a switch on or off.

**Allow switching apps after approval** lets a typed “Switch to” instruction
request a specific visible window in a running app. The destination must be
unique. Review the switch and then review input in the new window. Flow
drops the previous window’s permissions. A verified focus change can be
undone through a separate review.

**Offer a masked layout for this task** is separate from local vision.
If you choose to share with a compatible planner, a fully inspected window
can supply one diagram of the shared controls. It contains no app pixels.
Switching targets clears both choices.

**Browser** keeps the same private document under observation while paused.
Resume reviews the remaining work. A changed or lost document stops it.
Review the addresses in the plan. A later link with a different destination
requires another decision, even when the visible label matches. If a page
needs to open before planning, you can decline sharing after it opens.

**Drawing** requires a fully visible, empty surface and a verified rectangle
tool. “Draw a square” centers an 80 × 80 square. A web page must supply
the [vector editor](../src/computer/browser/editor/rectangle.js) or
[bitmap editor](../src/computer/browser/editor/raster.js) under a verified
script policy. Bitmap drawing also requires **Use local vision**. Flow
compares the entire rendered canvas with the editor’s pixels before and
after the drag. The result stays unsaved in the tab. If the page cannot
prove what a drag would do, Flow leaves drawing to you.

“Draft Subject with Hello” prepares text locally. “Submit Subject with Hello”
asks to send the exact value directly to the reviewed destination. Only a
narrow class of public single-field HTTPS forms with a matching receipt is
supported. Flow never types into a field that might submit on a keystroke.
A submission can persist after the private session closes. There is no
automatic retry or Undo for it.

See [tested capabilities and limitations](computer-use-results.md) for the
reviewed editor and [the live checkpoint](skydive.md#current-checkpoint)
for the desktop conversation.

## Current contract

Two Rust helpers ship with the desktop. `flow desktop` owns a single
task or watch over private pipes. `flow-control` is its scoped macOS
controller. The SwiftUI client supplies requests from typing or speech and shows
the decisions required by the current workflow. It never imports a legacy profile
or runs a checkout supplied by the user. The command-line simulation and
single-press workflow remain available.

| Capability | Behavior | Boundary |
|---|---|---|
| Planning | Resolve supported commands locally. Offer the selected CLI, local model or API provider when a proposal is needed. | Existing sharing settings apply. Eligible planners can receive a masked layout with permission. API planning is text only. |
| Review | Desktop conversation asks for confirmation of critical effects. The reviewed editor supports one plan review or individual action reviews. | Sensitive effects and plan changes need fresh review in the editor. An uncertain dispatch stops execution. |
| Targeting | Bind process ID, window ID and app identity. Resolve an enabled control by name or reference, then recheck before dispatch. Show controls briefly numbers accessible targets. | One visible standard window per app. Dialogs and ambiguous windows can block the task. |
| Native actions | AX press, replace a field, type, shortcuts, scroll, move, click, double-click, right-click, drag and app focus. Offline Open supports installed apps, known folders and web URLs. | Plain Undo and Redo send the app's shortcuts. See **Mac window actions** below. There is no system-wide rollback. Opening a URL or folder ends targeting of that destination until it is explicitly selected. |
| Observation | Use the selected window's Accessibility data. Optional vision uses one ScreenCaptureKit window image. Privacy Shield blocks known sensitive apps and window titles. Protected fields and detected credentials are excluded. Incomplete control lists block dispatch and capture. | The checks cannot detect every secret, hidden URL or image-only detail. Only share an appropriate target. |
| Verification | Inspect the window after dispatch. The log distinguishes field-value verification, visible changes and unverified effects. | A window change alone cannot prove that a business operation succeeded. Model conclusions are identified as planner reports. |
| Watches | A task can wait for a control. Independent local watches notify on a phrase or changed text and stop on cancellation, app exit or lost target. | No remote model, autonomous action or persistent background daemon. |

### Operational limits

A task has up to 32 steps (12 for Buttons), a five-minute decision timeout
and a 30-minute lifetime. A separate watch lasts only as long as the desktop session.
Model calls have deadlines. Stopping discards pending responses and
terminates owned processes. An HTTP request already received by a local
model may continue on its server. Escape and Stop do not undo actions.

Before dispatch, Flow compares macOS hardware input counts
without reading key values. Intervening clicks, pointer movement, scrolling
or keystrokes can pause the task or stop a dispatch. Recheck the target
before resuming.

## Additional operations

**Browser** opens a separate temporary Chromium profile over inherited pipes.
Use **Task tools → Start browser command session** with an empty browser
draft for step-by-step local commands. This session uses no AI and opens
a blank tab in a temporary profile. It cannot take over a planned task.
Try open, read page or selection, find, extract tables or links, show
controls, click, fill, select, press Enter, scroll, wait, tabs, back,
forward and reload. Use public content. In a planned browser task, the planner can see shared
page text, URLs, titles and controls. Editable values and selection reads stay local.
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

In the reviewed editor, **Listen continuously** uses the voice level stream
and an end-of-speech pause. End turn finishes manually. Stop mic releases
the recording.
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
