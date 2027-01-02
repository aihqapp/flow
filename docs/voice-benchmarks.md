# Ask voice benchmarks and shipping decisions

**Closed for now.** Keep the macOS system voice as the default, offer
Kanti Tiny and stream eligible replies on request. Keep the current
end-of-turn detector. Across 300 public clips, no tested replacement
reliably committed a complete question within 150 ms while preserving
transcription accuracy.

The 150 ms speech experiment asked whether Flow could commit a turn that
quickly. [ADR 0002](adr/0002-floating-conversation.md) sets a separate
research goal for accurate visual highlights. A draft, a highlight and
an audible reply each need their own measurement.

## What shipped

| Decision | Reason and boundary |
| --- | --- |
| [Reply voice and preview, PR #10](https://github.com/aihqapp/flow/pull/10) · `686b275` | In **General → Reply voice**, preview the same line with an installed Apple voice or the one bundled offline English Kanti Tiny voice. **Done** saves locally. System default is also the fallback for a missing Apple voice. This comparison covers macOS only. |
| [Trim Kanti's leading quiet](../desktop/KantiSpeech.swift) | Scan the first 120 ms, keep 5 ms before detected activity and retain the full signal if no onset is found. On 12 replies this approach removed about 80 ms of quiet. A fixed 90 ms cut removed some active audio on 11 of 12. |
| [Stream spoken replies, PR #11](https://github.com/aihqapp/flow/pull/11) · `87794ce` | Off by default. In **Ask → Voice chat**, enable **Stream spoken replies** with **Read new answers aloud** or standard **Voice chat**. Both voices can start on stable plain text. A provider can still revise or fail after words have been heard. |
| [Keep the existing pause detector](../src/input.rs) | The normal voiced path in `QuestionPause` uses 850 ms plus startup and level checks. Measured pauses vary. The 500 ms research baseline and the experimental adaptive rules do not set the shipping timeout. Standard Voice chat still requires Send. |

The [Ask playback guide](../README.md#continue-a-conversation-in-ask) describes the controls.
Kiro CLI, Kimi Code and OpenCode can provide answer chunks. Codex requires
an explicit final-answer phase. Unlabelled Codex output, Claude, Antigravity,
hands-free, Grill me and annotated questions wait for completion. Short or
complex replies may also wait. **Stop reading** silences the turn. **Cancel**
also cancels the request. The follow-up mic waits for completion and playback.
Only completed answers enter history. See the [provider filter](../src/ask/activity.rs),
[turn handling](../desktop/VoiceModel.swift) and [playback tests](../desktop/tests/AskSpeakerTests.swift).

## What changed our minds

1. **Voice choice.** Parakeet recognizes speech. Apple and Kanti produce it.
   Parakeet recognized all 80 Kanti-rendered synthetic prompts exactly,
   versus 70 of the original recordings. That comparison says how clearly
   the synthesizers rendered those prompts. It cannot show that a different
   reply voice improves recognition of a person. The first test favored
   Apple for warm onset. Trimming Kanti's leading quiet made it a practical
   option and left voice preference to the listener.
2. **Response time.** In the 20 matched streaming pairs on `87794ce`,
   Kanti's voice stage took 49 ms and Samantha's took 83 ms. The whole
   turn took 1,433 and 1,436 ms respectively. Most of the wait came
   before the speech request. Starting on a usable answer fragment helps
   only when it arrives early enough.
3. **Turn detection.** A pause can also precede a correction. A 410 ms
   hold preserved the scripted results but caused ten more premature
   endings than 500 ms on 80 public conversational clips. A 140 ms cutoff
   ended 226 of 300 turns early in both the rolling and stateful tests.
   A fast provisional draft can still omit the speaker's last words.

## Reference for the next model

The following rows use the same 300 public EDACC clips and 5,258 reference
words. The Flow baseline comes from the rolling recognition run. Each
latency is a median in milliseconds over that row's nonempty turns that
reached final activity. Word error includes all clips.

| Recognition path | Word error | Early / empty | Timed turns | Pause decision | Text ready | Kanti first word | Apple Samantha first word |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Standard Flow, Parakeet Unified | 24.69% | 46 / 2 | 252 | 940 | 1,102 | 1,453 | 1,465 |
| Rolling Parakeet, adaptive 650/1,200 | 21.28% | 31 / 2 | 267 | 843 | 843 | 1,242 | 1,258 |
| Stateful Nemotron, adaptive 650/1,200 | 29.06% | 41 / 13 | 246 | 667 | 667 | 1,042 | 1,051 |

**Why the faster paths stayed experimental.** Rolling Parakeet decoded
the observed audio repeatedly. On 240 common completions it saved a
median 359 ms to the first word with either voice. It also introduced 12
new early cuts and lost five previously exact transcripts. On the prior
validation split, the paired pause saving was only 25 ms with an interval
that included zero. Stateful Nemotron reused encoder and decoder state
but made 230 more word errors than standard Flow. That run also changed
the model, so it cannot isolate the effect of caching.

The timing clock starts at the last active audio frame. Standard Flow
starts final transcription after the pause decision. The experimental
paths can recognize speech during the pause. The first-word figures
combine local generation and muted playback events. Apple signals an
upcoming word. Kanti estimates progress from the player clock. These
measurements exclude user review, Send, live provider delays and sound
travel through the output device. No valid first-word event reached
150 ms in the rolling or stateful comparisons.

## Evidence and replay inputs

- [Voice, trimming and endpoint experiments](voice-benchmark-foundations.md)
  covers synthetic intent, targets, corrections, Stop, public speech and
  early automatic conversation trials.
- [Streaming and recognition experiments](voice-benchmark-streaming.md)
  covers the prototype, both voices and the 300-clip policy sweeps.
  Compare paired timings within each run. Baselines vary across runs.
- [Per-clip baseline CSV](voice-benchmark-baseline.csv) contains the three
  reference rows above, one line per public clip. Join to the original
  public subset by SHA-256 of the unpadded mono 16 kHz signed 16-bit
  little-endian PCM payload, excluding the WAV header. The hashes were
  verified against all 300 recordings. The CSV contains no audio or text
  from the speakers. Replaying requires the corresponding clips and
  reference transcripts separately.

CSV prefixes follow the table order (`flow`, `rolling`, `stateful`).
`edits` counts substitutions, insertions and deletions. Divide summed edits
by summed `words` for word error rate. `early` and `empty` are independent
0/1 flags. Timing cells are blank for either failure. `gate_ms` measures
pause decision, `ready_ms` measures transcript readiness and `kanti_ms`
and `apple_ms` measure first-word events from the same origin. Values are
rounded to hundredths of a millisecond.

**Scoring caveat.** The CSV preserves the original `exact` flags. Standard,
rolling and stateful runs respectively flagged 43, 48 and 19 exact matches,
while 46, 51 and 20 clips had zero reported word edits. The cause is
unresolved. Treat exact gains and losses as recorded flags. The WER
figures use edit counts. In a new run, check that zero edits and exact
agreement use the same normalized words before discarding transcripts.

## When to reopen

Revisit when a candidate can preserve final words with shorter lookahead,
distinguish a mid-sentence pause from a finished thought, or materially
improve voice quality or startup. These are proposed checks for a future
evaluation.

1. Rerun standard Flow alongside the candidate on the same hardware.
   Record model versions, lookahead, compute load and cold versus warm
   runs. Reuse the 80 development and 220 validation clips for regression.
   Use fresh public speech for confirmation because both splits have been
   examined repeatedly.
2. Score all clips, including empty and premature turns. Report per-clip
   gains and losses, missed corrections, wrong targets and interruptions.
   Compare exact transcripts and word error as well as the number of
   newly introduced cutoffs. Test false stops with negative examples.
3. Report the fraction of **all** turns reaching a correct commitment
   under 150 ms. Keep reversible feedback, final text and first audible
   speech separate. Pair common completions, report median and P95,
   and replay identical timed replies through both voices.
4. Before changing defaults, verify representative provider streams,
   interruption and actual audio output on supported devices. Preserve
   user choice and check that no spoken prefix repeats or restarts after
   cancellation.
