# Product direction

The three user goals are **Dictation, Ask and Computer Use**. This project
starts with a stock Hex companion. There is no downstream Hex fork.

## Decisions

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
The CLI supports single-turn Ask with Codex, speech or file input and one
simulated task. Stock Hex supplies its own existing UI. There is no Flow
desktop UI or real action executor in this trial.

| Next experiment | Completion evidence |
|---|---|
| Physical voice and upgrades | Run both input paths on two stock releases. Verify opt-out, cancellation, busy devices, microphone recovery and rollback. |
| Repo-aware Ask | Preserve scope across follow-ups, change of defaults and identity changes. Show unavailable skills and keep project access explicit. |
| Computer Use | Compare the controller against a disposable target. Verify that Stop wins over late results, no action repeats and targeting cannot silently change. Measure continuous speech separately. |
| Writing | Check per-app style, selection, preview, undo and exactly one landing. Preserve the input on error. |
| Annotate | Verify the reviewed crop reaches only the intended conversation. Measure idle overhead and cancellation before adding clips. |

Notes, history, spoken replies, transfer and sync remain future work.
Revisit packaging only if a validated requirement cannot be met by the
stock interface. A fork, installers, signing, update policy and release
date are open decisions.
