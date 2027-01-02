# What “like Skydive” means for Flow

**Interaction reference · 29 December 2026 · Computer Use**

**Read [ADR 0002](adr/0002-floating-conversation.md) first for the floating
conversation decisions, architecture and implementation plan.** Resume at
the [current checkpoint](#current-checkpoint).
The user accepted design A. Keep the tiny mark, status pill, Stop and expandable
composer. The open problem is what happens **after the app opens**.

Start on the desktop where the person is already working. They can say or type what they want, watch the assistant work in the actual app, and change their mind mid-task. The assistant can answer, point something out, or act. It checks what happened on screen before continuing. The person can take over at any time.

The user's example was a **single request** to describe Skydive in the chat, demonstrate its capabilities, make a video and take screenshots. They reported getting the whole result in **about 20 seconds**. The important part is how much the person could ask for in their own words while staying in the same session. A fast click inside a preselected test window measures only a small part of that experience.

## Start with the demonstration

On the demonstration Mac, search for `skydive-description.txt` to find the private **Skydive** research folder. Open `index.html` for the [Calculator excerpt](#what-the-recording-shows), `multi-app.html` for the [spoken requests across apps](#a-second-demonstration-across-apps) or `README.md` for research notes. Keep the recordings, screenshots and full transcript local and outside Git. The observations and supplied description below stand on their own.

### What the recording shows

The user supplied a silent **8.02-second excerpt**. The first frame already says **Working**. Times below are approximate offsets from that frame.

| Time in clip | Visible evidence |
| --- | --- |
| 0.00 s | Calculator shows 0 over a Finder window. An animated blue blossom floats above a dark **Working** pill with a visible stop square. |
| 2.10–2.50 s | The pointer moves across 7, ×, 8 and =. Calculator updates through the expression to **7 × 8 = 56**. The app stays visible. |
| 5.55 s | A shield and “Checking this action for safety…” appear briefly as a blue arrow and label start to form beside the answer. |
| 6.20 s | The arrow points directly to **56** with the word **Calculated**. The assistant shows the user where to look. |
| 7.20–8.02 s | The annotation disappears. Finder comes forward with a row selected. **Working** and Stop remain visible as the scene changes. |

No target picker or per-click review is visible during the excerpt. The safety message shows a status. It does not establish what was checked, how consent worked, or whether there was a timed review. The clip starts after the request and ends during work. It cannot establish voice behavior, total latency, completion of all deliverables, or which internal tools Skydive used.

### What the three screenshots add

| Capture | What to look for |
| --- | --- |
| 04.09.21 · `calculator.png` | The equation and result remain readable in Calculator beneath the compact overlay. |
| 04.09.51 · `working-context.png` | The same status floats over a different workspace. Part of Flow Practice is visible. The image alone cannot tell us who opened or controlled it. |
| 04.09.58 · `working-closeup.png` | Close view of the blossom, **Working** and the stop control. The compact view communicates both activity and how to intervene. |

## A second demonstration across apps

**29 December 2026** · Flow Annotate saved a 74.23-second video and a separate microphone track. The requests below come from its automatic transcript. Times are approximate offsets in the video. The timer and recording controls belong to Annotate.

| Time | What appears on screen or in the transcript |
| --- | --- |
| 0–6 s | **Connecting…** changes to **Listening** beside the blossom and Stop. |
| 7–12 s | “Show me visually some of the operations with the applications that you can do.” The speaker names no apps. |
| 16–21 s | The pill reads **Demonstrate app operations**. Calendar comes forward, **Today** is selected and the date changes. An arrow says **Jump to today**. |
| 23–31 s | Calculator appears over Calendar and shows **125 × 8 = 1,000** by 26 s. As **Listening** returns, blue arrows point to Calculator (**Run a calculation**) and Calendar (**Navigate dates**). |
| 35–43 s | The speaker asks about settings and another unfamiliar app. One word in the transcript is unclear. |
| 40–51 s | **Working** appears. A search for Skydive in **ChatGPT → Settings** opens its pane. The hotkey, model and mouse speed are visible. No setting visibly changes. |
| 51–64 s | **Demonstrate Mail** appears. A search in Mail leads to a selected result and an open conversation. Arrows say **Search messages** and **Open a thread**. **Listening** returns. No composing, sending or deleting is visible. |
| 70–73 s | The pointer rests on **Stop Skydive**. A small **Control computer** field with a microphone replaces the blossom. Dismissing it with × clears the marks and leaves Mail open. |

No target picker, **Finish recording**, manual submission or per-click approval appears between requests. The recording cannot establish who made each click or what permission was granted. Mail shows private content.

**What this adds.** An open-ended request led to a choice of examples, real navigation and explanations in place. At about 32 seconds, the person could still see both explanations while Skydive listened for the next request. The follow-up changed the direction of the same session. A request to “only point, don’t click” would set a different boundary. For Flow, a broad invitation to demonstrate should favor examples that avoid exposing private content.

## Skydive’s own description

The original account is stored with the private recordings. It describes
a voice and text session that stays on the desktop. The assistant observes
the current screen, identifies an object, acts, checks the result and
adjusts to new evidence. It can guide with temporary annotations, operate
the pointer and keyboard, work across apps and pause for a correction.
It checks focus and entered text before committing. Consequential actions
can require a handoff. These observations do not identify the underlying
model or implementation.

## What the user wants from Flow

These examples illustrate [ADR 0002](adr/0002-floating-conversation.md), which governs the floating conversation. The checkpoint below records what Flow has demonstrated.

- **Start anywhere.** “Open Notes”, “open Calculator” or “check this setting” should work from the desktop. Let the person speak freely or type in one small composer. Detect the end of speech, show what is happening and keep Stop available. The earlier path through provider and target selection, **Finish recording**, **Review task** and repeated click approvals made ordinary work harder for the user.
- **Understand the kind of help requested.** “Show me where to click” calls for a temporary mark that clears when the view changes. “Click it” calls for action on the current, unambiguous target. “Check that setting” means read and report its state without toggling it. “Draw a square in this document” should leave a real square in the document. A temporary overlay cannot prove an edit.
- **Stay with the person across apps.** Keep the goal and verified progress when the window changes. On “wait, the other one” or physical takeover, stop pending input, look again and resolve the correction. If two controls still match, point to the candidates and ask the smallest useful question. Never replay an action whose effect is uncertain.
- **Only critical risk requires approval.** Confirm the specific critical effect immediately before it occurs. Reobserve unexpected changes and clarify unresolved ambiguity without requesting routine approval. The separate reviewed editor has its own policy.
- **Keep setup out of the conversation.** Use local capabilities where reliable. When AI is needed, use the person’s configured CLI, own API key or local model within their sharing choices. Avoid silently expanding access or sending a screen to another provider.

## Current checkpoint

**Windows 0.1.36, 2 January 2027.** The workspace launcher stays visible
during a floating session. On Windows fixtures the compact indicator,
long request scroll, emergency stop, typed takeover and browser approval
were exercised. Practice runs in its own bundled process. Selecting an
inspected control prepares a draft and still requires review before a click.
The [comparison gallery](windows-ui/README.md) separates live host captures
from renderer fixtures. Physical microphone interruption and the entire
control-picker-to-approval path remain open.

**Windows 0.1.33, 2 January 2027.** On a disposable profile the System32
Notepad launcher opened classic Notepad. Flow rejected it. The new route
activates packaged Notepad directly and waits for stable window identity.
A typed floating command computed 125 times 8 in Calculator, cleared
Calculator and opened a verified new blank tab in packaged Notepad. The
new test window had two blank tabs. A separate existing window was left
open. The extracted package passed. A fully stopped Notepad restoring
synthetic nonblank tabs and physical voice interruption still need testing.

**Windows 0.1.31 workspace.** The Computer Use entry now leads into a
floating mark, status, Stop and expandable composer. In a disposable
desktop session, named and unpinned app switches, an interrupted task,
verified return, plan review, and stale destination rejection passed.
The physical spoken session below and unseen-workflow acceptance remain open.

**Windows 0.1.30 development build, 2 January.** One typed session in the
floating workspace opened Windows Calculator, computed 125 × 8, read back
1,000, cleared it to zero and opened Notepad as the Windows notes app.
It verified maximization, marked New tab, accepted “Click it” once, checked
the new blank tab, recapped verified effects and stopped. A second expression
(13 + 17) and cancelled and repeated button invocations were checked
separately. The first Calculator probe failed because the expression control
disappears when cleared. An operation still needs a readable equation.
The arrow is short-lived and bound to the original window and tab selection.
This covers Standard mode binary arithmetic and the packaged Windows 11
Notepad. It does not certify arbitrary expressions or other notes editors.
Next repeat with a physical microphone, audible interruption, target
correction and takeover on an isolated Windows desktop.

**Windows 0.1.28 development build.** The floating workspace resolved a
request to inspect controls in an unpinned WinForms app, switch to a WPF
app, inspect its controls and return to the first app. Both sets of
controls and the final foreground window were checked. The playback
fixture used the Windows synthesizer and a generated microphone WAV.
A sustained voice paused the reply, confirmed interruption after output
paused and released capture after silence. A short pulse paused and
resumed the same utterance. Next test a real speaker, room echo, headset
and a person correcting an active Calculator-to-Notes conversation.

**Windows 0.1.27 development build.** On 2 January the user chose
automatic listening after interruption while Hands-free remains enabled.
A generated WAV interrupted a running focus sequence between disposable
apps. Flow stopped switching, detected quiet, released the meter and
recognized a fresh “Pause listening” without a click. Stop, uncheck and
typed takeover also prevented rearm in separate runs. The interrupted
audio is discarded. Next repeat with a real microphone, a correction
and Calculator-to-Notes. Voice takeover during playback is still open.

**Windows 0.1.26 development build.** The floating fixture switched to
a named WinForms app, inspected its controls, switched to a named WPF
app, inspected that app and returned to the first window. A separate
live Codex run proposed a search for the middle word in a painted heading
and a switch to the destination. The reviewed plan passed local OCR and
foreground checks without changing the destination. Another live test
passed text planning and a separately approved two-app transfer. These
were synthetic fixtures. Next verify spoken interruption with physical
input during a long operation and the Calculator-to-Notes session.
No new Mac session was run on this machine.

**Windows 0.1.23.** The standalone WinForms fixture passed edit, read,
toggle, selection, stale state, replay, cancellation and password rejection
after requesting activation when shown. It still requires the fixture's
own root window to be in front. This does not qualify a continuous spoken
session across real applications.

**Windows 0.1.20 development build.** The local desktop fixture passed
direct selection by explicit process name without prior window selection,
a nine-step floating workflow, follow-ups, a unique control search and
Stop. The WinForms and WPF windows were disposable. Provider-proposed
geometry and focus operations only run directly for exact positive
sequences. Negation, duplicate actions and reordering require review.
This still needs a continuous spoken session spanning real applications
with interruptions, target changes and independent effect checks.

**1 January 2027 · Windows 0.1.18.** The signed-in Codex CLI recognized
two labeled shapes on a generated image. A second request used the label
under the blue shape to propose a search in window 1 and focus on window 2.
The installed helper repeated both checks after the MSI upgrade. Separately,
the packaged workspace ran a reviewed live text plan across disposable
WinForms and WPF windows. A mock image planner exercised the preview,
approval and local OCR path on a painted board. No live desktop image
went to the provider. Plans stay within eight supported operations on
selected windows. A final field replacement needs its own confirmation.
General autonomous control and spoken cross-app follow-ups remain open.

**1 January 2027 · Windows 0.1.16 development package.** One approved
sequence listed controls in a WinForms app, maximized and restored a WPF
window and focused the first app. The progress question recalled the
observed effects. Initial runs lost foreground permission or triggered
takeover. The test now sends the actual Run workflow gesture and avoids
assigning foreground rights during execution. The app preserves input
checks. A disposable CLI exercised a second plan, one image reply and
delayed cancellation. These tests do not establish live provider accuracy.
D04, D06, D14–D16 and D18 still need the uninterrupted real session,
including physical takeover, general planning and critical-effect review.
Keep the Mac checkpoint below separate.


**1 January 2027 · Windows development build 0.1.14.** The reviewed
editor read painted text and located a line using local OCR. A transfer
between two selected test processes produced one destination change.
A stale field, a closed target and Stop during a delayed provider
prevented further writes. These are bounded editor exercises. The
continuous floating conversation, open-ended cross-app planning, physical
speech interruption and D16 remain unverified on Windows. Resume the
Mac session at its existing checkpoint below.

**1 January 2027 · Windows development build 0.1.7.** On Windows x64,
Start on desktop opened a pinned reviewed task window and closing it
returned to the workspace. The installed reviewed editor read a local
browser fixture after approval and pressed one foreground Win32 button
exactly once. This provides no evidence for autonomous floating execution,
cross-app grounding, independent effect verification, spoken interruption
or D16. Keep the Mac checkpoint and acceptance gates below intact.

**1 January 2027 · Single build.** The user approved the integrated
desktop conversation and reviewed editor for every build. A clean export
with all 165 audio fixtures produced a signed app without a feature flag.
The bundle check found Start on desktop, the reviewed editor, Pin and
streaming and rejected an unversioned task through the plan-only route.
The rebuild check preserved signing identity. The staged recording bar
tests showed Pin beside Lock with Liquid Glass off and on. Local browser
checks covered a reviewed two-page plan and an explicit offline session
with tab switching, Undo, Redo and Finish. These checks do not establish
physical microphone or provider performance. The live limitations below
remain open.

**30 December · Confirmation on the same handoff build.** The repeat
waited for the actual speech-end event and the playback tail, except
during deliberate interruptions. The same five real apps passed in one
continuous automated session. The timings below retain the earlier
overlap failure. The repeat verified the combined navigation and switch
read 505 ms after recognition, clear in 169 ms, maximize in 212 ms and
the Notes activation in 994 ms (2.192 s from onset). Both answers about
the setting matched the independent observer. Both arrows were correct
and late (254 and 523 ms after recognition). The wait paused in 10 ms,
speech was interrupted, the summary was repeated, the correct app opened
and the scoped example saved two images and a decodable 4.46 s silent
clip. Spoken Stop ended listening and the session. No routine approvals
or duplicate actions were observed. The normal app launched in a private
test profile and quit cleanly.

Separately, five live Chromium checks used an isolated local website.
The Swift browser bridge test initially omitted a build dependency and
expected the older approval protocol. It now checks both configurations.
The planned version verifies one visit to each of two local destinations
in order. These browser checks exercise no live voice or remote AI.

**30 December · Handoff build after independent review.** The signed
audio driver (`c751ab421a45`) and separate test app (`39964cbb8338`)
have byte-identical CLI and controller helpers. The driver inserted
synthesized speech before voice activity detection, with live app audio
measurement and an independent state observer. One local conversation
covered the same five apps and words as below. First-attempt verified
timings include speech. These are single samples in seconds.

| Request | Result or arrow | After recognition | Speech ended |
|---|---:|---:|---:|
| Open System Settings | 2.32 | 0.074 | 3.97 |
| Point to Bluetooth | 2.04 | 0.258 | 2.96 |
| Click Bluetooth, then check Bluetooth | 3.14 | 0.512 | 4.42 |
| Is Bluetooth on? | 2.04 | 0.303 | 3.31 |
| Open Calculator and calculate 125 × 8 | 5.76 | 0.429 | 7.36 |
| Clear calc values | 2.30 | 0.169 | 3.69 |
| Open Notes | 1.63 | 0.073 | 2.84 |
| Maximize Notes | 2.26 | 0.225 | 4.04 |
| Where do I create a new note? | 2.97 | 0.520 | 3.92 |
| Click it | 2.19 | 0.969 | 3.83 |
| Actually open Clock during a wait | 2.56 | 0.066 | 3.77 |
| Move the pointer to Add a Clock | 2.72 | 0.176 | 4.54 |
| Open Dictionary | 1.85 | 0.067 | 3.05 |
| Maximize this window | 2.43 | 0.217 | 4.19 |

One sidebar activation and two reads agreed with the switch state.
Calculator went from 1,000 to 0. The Notes arrow made no edit. One blank
editor appeared after the follow-up. The original list count and both
window frames were restored. The pending wait paused in 9 ms without
dispatch. The pointer was already at the named target. Both requested
arrows missed 150 ms. No human microphone or speed claim follows from
these results.

Spoken Pause interrupted the summary. A later request started while
the repeated summary was still audible. Flow asked for a repeat and
did not switch apps. The timed driver continued in Dictionary, where
Flow could not verify the intended mark and withheld the media export.
Spoken Stop ended both listening and the session. Preserve this miss
alongside the earlier successful scoped export. For automated runs wait
for speech to end before the next command except when testing overlap.

Independent review added regressions for a pre-existing switch acquiring
a linked label, critical context above a named cell and tab selection
incorrectly arming a button-only read. All three reproduced before repair.

**30 December · Continuous voice run after the latency fixes.** The signed
test build (`479a94af8b4e`) kept one conversation across five real apps.
Synthesized speech entered before Silero and Parakeet Unified in real time.
The diagnostic driver supplied audio, never text or actions. The planner
was local. A separate observer checked changed state. App audio was metered.
Each row is one sample starting at detected speech onset, including the
utterance. The middle timing starts when Flow dispatched the recognized
request to the task layer. Speech completion includes the reply.

| Spoken request | Result or arrow | After recognition | Speech ended |
|---|---:|---:|---:|
| Open System Settings | 2.31 s | 71 ms | 3.96 s |
| Point to Bluetooth | 2.04 s | 263 ms | 2.97 s |
| Click Bluetooth, then check Bluetooth | 3.18 s | 520 ms | 4.46 s |
| Is Bluetooth on? | 2.05 s | 299 ms | 3.32 s |
| Open Calculator and calculate 125 × 8 | 5.75 s | 461 ms | 7.36 s |
| Clear calc values | 2.32 s | 175 ms | 3.70 s |
| Open Notes | 1.67 s | 75 ms | 2.88 s |
| Maximize Notes | 2.24 s | 218 ms | 4.02 s |
| Where do I create a new note? | 2.98 s | 561 ms | 3.91 s |
| Click it | 2.19 s | 970 ms | 3.85 s |
| Actually open Clock during a wait | 2.57 s | 64 ms | 3.78 s |
| Move the pointer to Add a Clock | 2.75 s | 198 ms | 4.58 s |
| Open Dictionary | 1.85 s | 71 ms | 3.06 s |
| Maximize this window | 2.40 s | 218 ms | 4.14 s |

The switch appeared after one sidebar press. Both answers agreed with its
independent binary read. The switch was never toggled. Calculator showed
1,000 then 0. Notes showed an arrow without editing, then one focused blank
editor on the first activation. Leaving it restored the previous row count.
Both maximized windows filled the usable frame to within one point and
were restored. The correction paused the pending wait in 13 ms with zero
receipts. No routine approval appeared. Both pointing turns missed 150 ms.
The click improved from 6.74 s to 2.19 s, including 1.22 s before the
recognized request. These individual samples do not establish a p95.

Earlier Settings runs exposed stale virtualized cell children, a search
field outside a split-view outline, a foreign extension link, a separately
labelled switch and a title change during a read. Flow stopped before
input on ambiguous targets. After one press it left an uncertain result
for inspection without retrying. Control reads now preserve traversal
order while sampling transient children early. A local switch inspection
cannot issue action handles or authorize a capture. After a press, only
the observation can repeat. A correlated title change still needs the
same frontmost window, AX root, launch, geometry and uninterrupted scope.

A second interruption cut off the spoken summary at speech onset. Repeating
the question produced a 12-item recent history, with a generic account
of pointer movement. The requested demonstration pointed without pressing,
saved two control-only screenshots and a silent, decodable 4.48 s H.264
clip, and finished speaking 16.26 s after onset. It did not record the
whole app. Spoken Stop ended input and listening in 1.69 s. The test
driver exited normally. Evidence is limited to this automated audio
path. Human speech, physical takeover, a manual speed comparison and
the remaining coverage below still need separate evidence.

**30 December · Follow-up on the 6.74 s click.** The first investigation
found 293 of 319 main-thread samples in native outline reads. A warm
five-pair comparison in Notes reduced median read time from 611 to 125 ms
for the same 304 nodes. Semantic fields matched. Virtualized bounds
sometimes varied on both builds. A local click now uses one observation
for initial binding, another immediately before dispatch and a separate
readback. Replacing the object still prevents input.

In a single real-app session with synthetic speech, the first activation
stopped before input as the tree changed from 303 to 304 objects. A repeat
took 2.09 s from detected speech onset, including 885 ms after recognition.
The independent observer found a newly focused empty editor, a disabled
trigger and two additional rows including the date heading. Leaving the
empty item restored the original 34 rows. The spoken correction interrupted
a pending wait in 13 ms without dispatch. Clock pointer movement, Dictionary
resize, audible responses and spoken Stop worked. The first video export
outlasted its arrow. A repeat produced two control images and a silent clip.
Ignoring only the empty layout leaf still blocked two first-stage reads.
The final comparison discards nested, empty disabled layout objects only
after privacy and ancestry checks. A named descendant or a replaced
control still blocks the press. A human microphone and manual speed
comparison remain open.

**30 December 2026 · Separate ADR 0002 build, adoption pending.** Resume
with the [real session acceptance criteria](adr/0002-floating-conversation.md#real-session-acceptance).
The next missing proof is a person speaking into the physical microphone
in the uninstrumented build, including correction during speech playback
and physical takeover. Preserve the installed copy and the previous test
app. The tests below establish real desktop effects with a controlled audio
source. They do not establish room acoustics or human recognition accuracy.

**30 December · Final continuous session in real macOS apps**

The final signed harness (`8bd588e79348`) used the same speech path
described below, with no restart, typed commands, manual target selection
or routine approvals. It spoke the verified results. The input source was
synthesized speech, not a person at the microphone. Times start at detected
speech onset, include the remaining utterance, and are individual samples.

| Request | First verified result or arrow | Spoken reply finished |
|---|---:|---:|
| Open Calculator and calculate 125 × 8 | 5.99 s | 7.97 s |
| Clear calc values | 2.33 s | 3.70 s |
| Open Notes | 1.64 s | 2.86 s |
| Maximize Notes | 2.22 s | 3.97 s |
| Where do I create a new note? | 4.39 s | 5.31 s |
| Same question after the reference expired | 4.22 s | 5.12 s |
| Click it | 6.74 s | 8.38 s |
| Actually open Clock, interrupting a wait | 2.63 s | 3.83 s |

An independent observer checked the expression, 1,000 → 0, the same Notes
window filling the visible frame to within one point at the bottom, two
arrows without edits and one newly focused blank editor. The status pill
previously overlapped the arrow. The panel now keeps the result card out
of the way, tries the other side and repeats a transient hit test once.
Window Server showed disjoint frames on the first attempt. Both arrows
missed 150 ms. The final click took 5.48 s after recognition. Investigate
readback and identity validation in large native windows before optimizing
speech alone. Restore checks confirmed the original geometry and list size.

When speech interrupted a pending wait, it paused after 12 ms with zero
receipts. The correction opened Clock. A second interruption cut off the
spoken summary, a repeat spoke the verified history and “Stop Flow” ended
the session. The uninstrumented signed build (`bebce48f0eb2`) has matching
CLI and controller signatures. It passed a separate isolated launch and
normal quit. All 12 recorded binary hashes for the previous four app
copies matched. No installation was changed.

**30 December · Earlier continuous run and failures**

The instrumented, signed test build (CDHash prefix `b30138a870b7`) used
the floating panel, local planning, integrated Silero VAD and the available
Parakeet Unified model. A test source delivered synthesized speech in real
time before VAD. No transcript, target or action was injected. A previous
physical-input attempt did not recognize the Mac's own speaker playback.
The output check combined spoken ranges and a nonzero meter on app audio.
It cannot establish what a human listener heard. There were zero approval
prompts for routine steps. No critical effect was requested live.

Times in seconds start at the listener's speech onset, including the rest
of the utterance. Each row is a single observation. The middle column is
the time to verified completion or the visible arrow. The last column
includes the spoken response. These are neither percentiles nor a manual
speed comparison.

| Spoken request and independent observation | Result | Speech ended |
|---|---:|---:|
| Open Calculator and compute 125 × 8. The displayed expression and value were 125 × 8 and 1,000. | 5.90 | 7.89 |
| Clear calc values. Same display changed from 1,000 to 0. | 2.21 | 3.58 |
| Open Notes. The requested process came forward. | 1.62 | 2.84 |
| Maximize Notes. Same window changed from (0,61,1147,629) to (0,34,1147,655). Usable height was 656. | 2.23 | 3.98 |
| Where do I create a new note? The first lookup succeeded but the arrow failed. A repeated request showed the arrow without editing. | 4.18 on repeat | 5.10 on repeat |
| Click it. One new blank editor gained focus and the creation control became disabled. | 5.66 | 7.30 |
| Actually open Clock, during a pending wait. The old job paused in 15 ms with zero receipts. Clock came forward. | 2.61 | 3.81 |

The first “click it” overlapped the spoken blocker. It interrupted speech
and Flow asked for a repeat. A subsequent attempt to refer to the missing
arrow failed safely. The successful point and activation above happened
later in the same session. Leaving the empty editor removed the temporary
note and date heading. The list returned from 36 to 34 rows. Notes and
Dictionary were restored to their original sizes and positions.

- Asking for a demonstration, screenshots and a video in Clock produced a
  visible mark, two PNGs and a playable 1.7 s silent H.264 clip of the
  **overlay only**. Flow disclosed that the requested app recording was
  incomplete. This does not satisfy the open-ended capture requirement.
- A progress summary described verified work. Interrupting the summary
  stopped speech, the next request got another summary and “Stop Flow”
  ended listening and the conversation. No input followed cancellation.
- Two further failures were reproduced separately. A named move to a menu
  button had no pointer evidence. The controller now recognizes this role
  and missing evidence stops before dispatch. On Clock the observed state
  changed from off to on the named control, with no click. Dictionary
  applied a resize despite an AX setter error. Flow now checks the retained
  AX window and the same Window Server ID before claiming success, without
  sending the write again. Both apps ended one point short at the bottom.
  No other geometry difference is accepted.
- Three diagnostic runs raised a macOS crash report on test teardown.
  The test driver called process exit inside the embedded event loop.
  After removing that call, normal app termination returned status zero
  without a further report. The production build contains no test driver.

**Remaining coverage.** Test the selected provider on a goal needing AI,
a previously unseen site, other settings surfaces, persistent drawing, physical
takeover and a matched human baseline. First-use latency, sub-150 ms
highlight accuracy, arbitrary opaque canvases and full app capture remain
unproven. Keep automated and simulated browser results separate.

**Earlier diagnostic evidence · 29 December**

- **29 December, 19:37 · Real Calculator, partial session.** The driver
  used the floating Swift panel, locally synthesized audio through Silero,
  and the signed Conversation Update speech host and helpers. Planning was
  offline. The last verified effect was bringing the existing Calculator
  window forward. A separate observer confirmed its display was nonzero.
  For “clear calc values” Flow produced “Clear value” and located **All
  Clear**. The [button policy](../src/computer/plan/policy.rs) classified
  it as sensitive and asked for confirmation. This is the first failure
  against [D16](adr/0002-floating-conversation.md#applying-d16). No input
  was dispatched for the clear and the display remained nonzero.
  “Pause task” paused the pending review with zero actions recorded.
  Playback callbacks logged the launch, confirmation and pause messages.
  The run ended before Notes. It did not prove physical microphone input,
  audibility, interruption during dispatch or a successful correction.
  Resume at the approval decision, then verify the actual effect and
  continue across apps in the same session.
- The separate floating build uses the selected local recognizer and a
  500 ms quiet interval. The lab's streaming recognizer, Smart Turn and
  continuous OCR pipeline are separate. Earlier fixture and bridge checks
  do not establish live conversation behavior.
- A development run against real TextEdit passed **open → point to
  Document Actions → Stop Flow** in one floating session. Flow identified
  the disposable document, generated “The app is open” and “I found it”,
  showed a separate non-interactive floating panel and returned to listening.
  Spoken Stop ended the session. The replies produced 101 and 77 non-silent
  buffers, respectively. Audio was synthesized locally and passed through
  Silero and the test copy's local recognizer. The running panel used working
  tree Swift and development helpers. No human microphone, audible output,
  paid planner or new signed app was exercised by that run.
- Earlier in the same check, a missing optional description on a document
  body had stopped a read-only lookup. An unrelated unresolved button
  subrole had blocked an entire native outline. A later successful lookup
  still produced no arrow because two system layers spanned the display.
  Keep the read-only evidence isolated from input. A visible arrow needs
  its own check, independent of a successful lookup.
- **Pending TextEdit resize diagnostic.** On the same temporary TextEdit
  document, the app accepted the requested origin and width and ended one
  logical point short of the usable height. The first controller stopped
  after a move as the two geometry sources updated at different times.
  The subsequent run rejected the final height. The original geometry was
  restored. The latest change requires both observations to agree and allows
  only that inward one-point difference at the bottom. Verify it on the
  unlocked Mac before treating resize as working.
- The separate signed update passed build, signature and rebuild checks.
  For the TextEdit diagnostic on the original Mac, use `target/Conversation Update/Verification/verify`
  from the project directory, quoting the path. This local command needs the
  unlocked desktop and the existing test copy's speech host. Its companion
  `Verification.md` records what is exercised. Run the smallest unresolved
  check and inspect the visible result. The final asynchronous arrow identity
  check also needs live confirmation. Neither app installation was replaced.

### What the experiments settled

The private Mac reports are outside Git. Identify them by experiment.
Keep recordings, models and personal window content local.

| Evidence | Carry forward |
| --- | --- |
| Mirage visual replay prototype | Continuous native OCR on changes, selective second opinions for ambiguous regions and independent verification. Across three replays 24/24 timed changes arrived within 150 ms. The difficult symbol was outside that set and took 312–339 ms to verify. Disabling Mirage left 30/31 localizations. This is replay evidence. Skydive's use of Mirage is unknown. |
| Voice architecture study and Ultra turn timing prototype | Separate listening, interpretation, reversible feedback, execution and speech output. Parakeet Ultra with immediate interruption halted 80/80 separate Stop clips, 73 within 150 ms. It passed 78/80 scenarios with 23/44 clean fast highlights. Adding Smart Turn produced 25/44 clean fast highlights and increased conflicting previews from 2 to 11. Neither a prediction nor an end-of-turn score grants permission to act. |
| `target/Conversation/Verification.md` and `Review.md` when available locally | The earlier signed build proved limited pieces. Keep its interruption and identity checks. The live complaints above take precedence over any inference from fixture results. |

## How to use the earlier research

The [13-project source study](computer-use-research.md) documents possible techniques. Its initial trials used isolated Flow fixtures. The [plan approval ADR](adr/0001-computer-use-plans.md) and [acceptance tests](computer-use-acceptance.md) cover execution and safeguards. They leave a separate question open. Can a person simply ask for help, see the right thing happen, and steer it as it happens?

| Study | Lesson to carry forward |
| --- | --- |
| Freefall and Dive Makeup | Summon help where the person is working. Point without changing the app. Remove stale marks. |
| BUADive | Group predictable work, wait locally for a specific effect and let an interruption cancel queued actions. Preserve enough progress to resume safely. |
| ThinkFlowLab openSkydive | Describe expected outcomes for multiple steps. Recheck the target when the view changes. |
| OpenSkydive variants and Opensky | Resolve clear targets and numbered choices locally where possible. Keep guidance separate from clicks and reject stale choices. The projects have distinct implementations. |
| localdive | Where Accessibility is sparse, use fresh local visual evidence to locate and verify the specific target. Unrelated pixel changes or a stable screen cannot establish success. |
| Flow | Preserve scope, privacy, approvals and recovery. Plan once when useful, execute and verify locally while expectations hold, and ask AI for help with genuine uncertainty. |

The user identified [NVIDIA NOCA](https://github.com/NVIDIA/NOCA) as part of Flow’s history. [Flow’s controller history](https://github.com/aihqapp/flow/commit/135cd4d) and model routing are engineering context. The experience above should work across unfamiliar apps without a script for each example. Nothing here establishes Skydive’s architecture or authorizes a change to Flow.

## How to judge a future comparison

Start both the person and Flow in the same ordinary workspace. Time the request through the verified outcome, including speaking or typing, app discovery, planning, human decisions, waiting, visual checks and reporting. Also record the first useful response, how many times the person intervenes, and how quickly a correction stops further input. Compare with a person doing the same work by hand. Count wrong targets, extra edits and unverified results even on fast runs.

Try an unfamiliar app, a changed layout, a mid-task correction and a request that crosses apps. For “only point”, check that the app stayed unchanged. For a demonstration, verify both the actions and the labels. For “do it”, inspect the actual result after the overlay clears. The earlier native timing started after target selection and excluded speech and human review time. Neither those trials nor the reported 20 seconds establish a general speed advantage.
