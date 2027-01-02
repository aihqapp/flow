# OpenUltron on Windows

Static review of [OpenUltron at fd61f01](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/README.md).
The project describes a Windows Calculator demonstration and an Android
emulator demonstration. We did not run either app or the upstream tests.

## What the source shows

- **Speech.** The [listener](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/frontend/src/pages/UltronPage.tsx#L1870-L1885)
  starts transcription during a pause. A draft judged complete can shorten
  the wait. The [turn handler](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/frontend/src/pages/UltronPage.tsx#L1507-L1569)
  allows follow-ups during a wake window and checks whether listening was
  interrupted while transcription was pending.
- **Desktop control.** [Pilot](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/server/pilot_mode.py#L658-L751)
  gives the model the request, recent action results and current screen.
  It can execute several streamed commands before looking again. Opening
  a window forces another observation. The [Windows executor](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/server/desktop_control.py#L1336-L1353)
  uses UI Automation and checks focus before sending keys to a resolved window.
- **Completion.** After acting in the same reply, Pilot checks whether
  [each reported number occurs in the new screen text](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/server/pilot_mode.py#L558-L562).
  A miss or a summary without numbers triggers another model round.
  A [fresh reply can declare completion directly](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/server/pilot_mode.py#L703-L709).
  A zero in a different control could satisfy the substring check while
  the Calculator display still reads 1,000.
- **Tests.** One [simulated mouse takeover](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/tests/test_pilot_mode.py#L476-L492)
  prevents the second and third typing calls. Another [fixture](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/tests/test_pilot_mode.py#L252-L267)
  explicitly expects three identical clicks in one reply to run. Neither
  measures input cancellation on hardware.

## Implications for Flow

Two candidates for experiments are starting transcription during a pause
and injecting takeover between queued actions. Measure premature submission
and any input after interruption. Keep [ADR 0002](adr/0002-floating-conversation.md#real-session-acceptance)
as the acceptance test. Clearing Calculator requires a transition from a
nonzero value to the cleared state on the same display. The upstream
examples establish no macOS latency, audible playback or cross-app result.

## Why a spoken correction can disappear in Flow

In Flow at `e6c86b7`, [the listener](../desktop/ContinuousListener.swift#L287-L349)
stops speech and interrupts work at voice onset. If onset overlapped playback
or its echo guard, Stop and Pause still work. Other transcripts trigger a
repeat request before the planner sees them, even if recognized correctly.
The [guard](../desktop/ContinuousListener.swift#L177-L207) lasts up to 800 ms
after playback and can clear after 240 ms when the microphone buffer is idle.
The [speech test](../desktop/tests/ComputerSpeechTests.swift#L105-L114)
protects against acting on a mixed command.

The [recorded miss](skydive.md#L149-L154) and [successful repeat](skydive.md#L95-L108)
show why waiting for playback changes the result. OpenUltron's
[optional interruption handling](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/frontend/src/pages/UltronPage.tsx#L1507-L1543)
can pass speech distinct from its reply through normal wake and noise checks.
Word differences alone do not establish who spoke or authorize desktop input.

### Proposed experiment

Hold the build, speaker volume and initial workspace fixed. Ask for a summary,
then say “Actually, open Clock” during playback, just after it ends and after
one second of silence. Include playback alone and a halfway correction that
shares words with the reply. Repeat with speakers and headphones. Record
timing, overlap decision, routing and independently observed frontmost app
without retaining audio or transcripts. Count requests for repetition,
continued old actions, wrong targets and duplicate launches separately.

First evaluate an alternative decision in observation only. Require the old
action to stop immediately, no action from echo or ambiguous speech, and
exactly one verified switch on clear corrections before considering adoption.
Repeat the full [acceptance session](adr/0002-floating-conversation.md#real-session-acceptance)
with unfamiliar wording and physical takeover.

## Visual feedback worth testing

The [cursor renderer](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/cursor_render.py#L93-L188)
draws a fading trail, brackets around the target, a click ripple and a
small label with the step and verb. The [overlay](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/pilot_cursor.py#L1-L8)
lets input pass through. The [status pill](https://github.com/codeWithNitish01/OpenUltron/blob/fd61f014b1da1b4125da498b3340102993c490bc/src/ultron/pilot_pill.py#L103-L135)
shows elapsed time and a stop shortcut alongside progress.

For Flow, test a temporary target outline and short action verb beside
the existing arrow. Distinguish a dispatched click from a verified
result. Clear the outline on interruption or changed focus and keep
private typed text out of the overlay. Keep Stop visible. See the
[Flow trial](skydive.md#current-checkpoint) for what was implemented and tested locally.
