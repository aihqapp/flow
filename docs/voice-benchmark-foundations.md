# Early voice benchmarks

[Voice benchmark index and shipping decisions](voice-benchmarks.md)

The fastest reply buffer often contained silence. A shorter pause preserved the synthetic command scores but cut off more public conversation clips. For future comparisons, keep **first active sound**, **first confirmed transcript** and **first correct visible highlight** separate. Only the last measures the [under-150 ms highlight goal](adr/0002-floating-conversation.md).

The research runs used an Apple M5 Pro, [Kanti Tiny 1.0.1](https://github.com/kantiai/kanti-tts/tree/885c4bd9a292bd1538ec7192a98d0431f23ce520) for synthesis and [Parakeet Ultra Core ML](https://huggingface.co/FluidInference/parakeet-ultra-coreml/tree/95eaa59a39d4394f047a4dc5cce480388a60d1b6) for recognition. The last section covers Flow with Unified. Times are medians in milliseconds with nearest-rank P95 in parentheses unless labeled otherwise. Speech end means the last active 10 ms frame. Early releases count as failures and are excluded from release timing.

## Synthetic commands

The Ultra Direct Command replay regenerated all 80 assigned Samantha, Daniel and Karen inputs with matching PCM hashes on macOS 27.3.1. Kanti rendered the same phrases at 24 kHz, resampled to 16 kHz, with the same padding and 60, 260 and 400 ms gaps. All 50 upstream Kanti sample checks passed. The two arms contained 74 and 62 distinct waveforms respectively. Three warmed workers used CPU and Neural Engine, paced 10 ms frames, alternating order within each pair and 500 ms of quiet. Only audio entered recognition. The selector used archived screen labels. No screen or app received input.

| Score | Original voices | Kanti |
|---|---:|---:|
| Exact normalized transcript | 70/80 | 80/80 |
| Final intent or control proxy | 78/80 | 80/80 |
| Correct ordered targets | 42/44 | 44/44 |
| Wrong named / missing required target | 0 / 2 | 0 / 0 |
| Stop / redirect | 4/4 · 3/4 | 4/4 · 4/4 |
| Correction / cancellation / negation | 12/12 · 8/8 · 4/4 | 12/12 · 8/8 · 4/4 |
| Absent target withheld | 16/16 | 16/16 |
| Conflicting provisional targets | 4/80 | 12/80 |
| Clean candidate under 150 ms | 33/44 | 35/44 |
| Direct requests only | 16/20 | 19/20 |
| Corrections only | 8/12 | 4/12 |

Scoring omitted completed steps on interruptions. Four duplicate cases tested transcript fidelity only. Six absent names were misheard but safely withheld in the original arm. A clean candidate needed a correct final interpretation, a correct proposal after speech and no conflicting proposal. Conflicts affected three delayed corrections and one cancellation with the originals, eight and four with Kanti. These proposals preceded verification and drawing. The separate archived direct run reported 16/20 fast verified direct highlights.

| Timing | Original voices | Kanti |
|---|---:|---:|
| Detection from onset, eight interruptions | 32.1 (34.3) | 32.3 (33.5) |
| First raw reading after speech | 79.4 (97.6) | 78.9 (90.2) |
| Selected reading after speech | 143.4 (233.4) | 141.8 (224.0) |
| Release after speech | 502.0 (504.1) | 502.3 (503.7) |
| First active frame to release | 1,576.8 (3,003.1) | 1,467.1 (2,942.0) |

Median speech spans were 1,075 and 965 ms. No endpoint fired early. Excluding 41 pairs near sampled background CPU activity left first readings of 80.2 and 78.9 ms and both releases at 502 ms. GPU and thermal effects remain unknown. The full run restarted after a compilation and warmup failure. Cached startup through warmup took 302 ms.

## Reply synthesis and interruption

Five fresh processes per engine rendered the same 12 English replies, with one cold and 11 warm renders each. Cold includes initialization and excludes process launch. Apple used the default offline speech writer. Kanti used its native callback. Real-time factor divides completion time by generated duration including silence. Three extra passes estimated the first active frame above RMS 125/32768 after allowing enough buffering to avoid underrun. The first series overlapped background Core ML compilation.

| Measure | Apple | Kanti |
|---|---:|---:|
| Fresh first PCM / complete | 446.8 / 461.6 | 9.7 / 23.3 |
| Warm first PCM | 10.0 (37.2) | 3.5 (5.1) |
| Warm complete | 36.0 (55.2) | 27.8 (68.8) |
| Warm real-time factor | 0.0155 (0.0330) | 0.0137 (0.0151) |
| Warm duration / leading quiet | 1,696 / 0 | 1,984 / 90 |
| Estimated active onset, fresh / warm | 608.9 / 14.5 | 102.8 / 94.3 |
| Synthesis remaining after stop request | 41.2 | 64.0 |

Five first-buffer stop probes per engine all rendered the full five-second prompt. Apple declined the offline stop and Kanti's callback provided no cancellation return. This leaves audible cutoff unmeasured. Across eight original interruption clips with the same fixed reply, speech end to first PCM took 509.3 / 506.2 ms, estimated active onset 509.3 / 596.2 ms and completion 522.8 / 520.9 ms in Apple / Kanti order. This excluded planning, actions, display and hardware.

### Leading silence

Eight balanced rounds per arm produced 384 renders. Adaptive trimming kept 5 ms before the first 60-sample window reaching RMS 64/32768 at 24 kHz and left audio intact if none qualified within 120 ms. It removed 75–85 ms (median 80) with zero active 1 ms windows lost. A fixed 90 ms cut removed 1–6 active milliseconds on 11/12 replies.

| Measure | Apple | Stock Kanti | Adaptive trim | Fixed cut |
|---|---:|---:|---:|---:|
| Fresh estimated onset | 460.1 | 99.0 | 19.9 | 9.9 |
| Warm usable PCM | 9.5 (36.0) | 3.1 (4.6) | 3.9 (5.4) | 4.0 (5.3) |
| Warm onset, 10 ms frames | 10.7 (37.1) | 93.0 (103.1) | 13.5 (18.7) | 4.1 (13.7) |
| Warm onset, 1 ms frames | 15.7 (41.0) | 91.9 (97.1) | 11.8 (13.3) | 4.1 (7.7) |
| Warm complete | 35.6 (54.0) | 24.3 (60.3) | 24.1 (60.2) | 24.3 (60.1) |
| Warm real-time factor | 0.016 | 0.012 | 0.013 | 0.013 |
| Speech end to estimated reply onset | 512.6 | 598.5 | 520.2 | 510.2 |

The last row used eight shared CPU Ultra endpoints (501.9 ms median) and concurrent reply workers. Compare within that run. Ultra readbacks in both studies scored 9/12 exact and 11/12 allowing numeric formatting for every voice and trim. No listening test checked quality or clipped consonants.

## When to confirm a command

Each policy took its first eligible decision from the same 160 paced Ultra traces. The hard cutoff accepted whatever was ready. Sealed policies waited for selection. Each cell gives **original / Kanti** counts out of 80 per voice or median release in ms.

| Quiet policy | Correct | Early | Wrong named | Missing | Release |
|---|---:|---:|---:|---:|---:|
| Baseline 500 | 78 / 80 | 0 / 0 | 0 / 0 | 2 / 0 | 502 / 502 |
| Hard 140 | 59 / 64 | 20 / 16 | 11 / 12 | 6 / 4 | 142 / 142 |
| Sealed 140 | 62 / 64 | 16 / 16 | 11 / 12 | 5 / 4 | 142 / 142 |
| Cadence, minimum 120 | 62 / 64 | 16 / 16 | 11 / 12 | 5 / 4 | 222 / 137 |
| Sealed 270 | 70 / 76 | 8 / 4 | 4 / 4 | 3 / 0 | 272 / 272 |
| Sealed 400 | 74 / 76 | 4 / 4 | 4 / 4 | 2 / 0 | 402 / 402 |
| Sealed 410 | 78 / 80 | 0 / 0 | 0 / 0 | 2 / 0 | 412 / 412 |
| Early controls | 76 / 76 | 2 / 4 | 0 / 0 | 4 / 4 | 412 / 412 |
| Explicit controls | 78 / 80 | 0 / 0 | 0 / 0 | 2 / 0 | 412 / 412 |

Hard 140 lost every delayed repair and redirect, leaving 52 / 64 exact transcripts. Identical audio and label prefixes in 16 comparisons concealed later corrections or cancellations. The shortest tested fixed hold preserving all baseline transcripts, 410 ms, had one frame of margin over the scripted maximum. Early controls allowed Stop, cancellation or avoidance at 120 ms and otherwise waited 410 ms. Excluding wait and avoidance after seeing failures preserved baseline scores with 10 fast correct controls for the originals and 12 for Kanti. This variant needs independent validation.

Reversible drafts at 140 ms were correct under 150 ms on 78/80 original and 80/80 Kanti final pauses, identifiable only in hindsight. Earlier pauses required 24 / 16 withdrawals including 11 / 12 named proposals.

## Public speech

**Archived scenario audit.** A separate 80-case set used 76 commands spliced from public words and four whole Stop recordings (65 distinct waveforms). Eleven source words could not be retrieved. Rescoring event traces at 410 ms retained the selected text underlying 78/80 tasks, including two Stop failures. No display or execution rerun occurred. Original fast status reached 80/80 and tentative intent 79/80, with earlier conflicting text in 12 cases. Verified highlights reached 27/44 under 150 ms and **23/44** without additional unconfirmed outlines. Two showed conflicting outlines. Across 44 highlights latency was 124 (477) ms.

**Whole Stop recordings.** On 80 separate public Speech Commands speakers, onset was fast on 76/80 and exact drafts fast on 77/80. Both 500 and 410 ms holds yielded 68/80 literal final matches with one early release. Early explicit controls yielded 66/80 correct complete results and three early releases. Positive clips alone cannot measure false activations. No pending action or playback was stopped.

**Paced conversation.** The first [EDACC](https://doi.org/10.7488/ds/7914) sample used 16 eligible clips per group across five groups, 1,148 reference words and no label hints. Word error rate (WER) counts edits in the first release divided by reference words. Later activity can include noise or another speaker. Fast drafts arrived under 150 ms after final activity. Agreement compares with the selected final words and exactness with the reference.

| Hold | Release | Early | WER | Fast drafts | Agreed | Exact |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 502 | 18/80 | 27.26% | 62 | 33 | 13 |
| 410 | 412 | 28/80 | 32.93% | 52 | 26 | 11 |

Even 490 ms added one cutoff (28.6% WER). Known full boundaries yielded 17.42% WER. Onset took 32 ms and was fast on all 80. At 410 ms the available drafts took 142 (142.5) ms and 98 earlier pauses across 54 clips needed withdrawal.

### Longer holds on 300 EDACC clips

The next run used all 5,258 reference words, developing on the earlier 80 clips and holding out 220 by clip. The bounded rule extended 900 ms to 1,200 ms for at most two words, continuation cues or a prior pause of at least 500 ms. Counts include early failures in the denominator. Mean holds exclude them.

| Policy | WER | Early | Fast drafts | Agreed | Mean hold |
|---|---:|---:|---:|---:|---:|
| Fixed 500 | 36.59% | 113 | 187 | 113 | 500 |
| Fixed 900 | 23.37% | 43 | 257 | 158 | 900 |
| Fixed 1,000 | 21.41% | 32 | 268 | 163 | 1,000 |
| Fixed 1,050 | 20.18% | 28 | 272 | 167 | 1,050 |
| Bounded | 18.92% | 24 | 276 | 173 | 1,035 |
| Fixed 1,200 | 17.46% | 16 | 284 | 178 | 1,200 |

Bounded reduced edits from 1,924 to 995 versus 500 ms, improving 82 clips and worsening four. Held-out WER fell from 39.37% to 19.37% and cutoffs from 95 to 20. The paired 95% bootstrap interval for the reduction was 15.27–25.06 percentage points. Against the retrospective 1,050 ms comparison (20.75% held-out WER), the interval crossed zero (−1.15 to +3.93 points). Speakers could repeat across clips.

Bounded holds took 900 (1,200) ms. Drafts took 142.0 (142.4) ms, 103 changed and only 57 matched the reference. Earlier pauses required 620 withdrawals across 213 clips. Moving the checkpoint to 120 ms yielded 121.9 ms median and reduced agreement from 173 to 159.

This run skipped between candidate pauses and simulated holds on the audio timeline. Draft timing excluded segment preparation for long clips. Excluding 25 chunked clips, WER fell from 31.27% to 17.67%. Ten short real-time checks matched all 20 endpoint and transcript decisions. The original 80 yielded 26.66% baseline WER here versus 27.26% when paced continuously.

## Standard Voice chat at `686b275`

The signed app and helper used real-time fixtures, an 850 ms quiet check and Parakeet Unified English Q8_0. A separate warmed, muted build of the playback components reported the first word. Apple signaled an upcoming word and Kanti polled its player every 40 ms. The input clock was approximate. These measurements cover standard Voice chat, separate from the floating desktop listener.

| Reply and voice | Runs | End to transcribing | Recognition | Transcript to speak | Speak to word | End to word (range) |
|---|---:|---:|---:|---:|---:|---:|
| Generated, Kanti | 5 | 978.5 | 101.4 | 1,198.8 | 49.5 | 2,340.4 (2,301–2,438) |
| Generated, Samantha | 5 | 958.9 | 102.7 | 1,223.5 | 81.1 | 2,348.7 (2,298–2,410) |
| Prepared, Kanti | 15 | 963.6 | 144.3 | 0.1 | 53.7 | 1,125.9 (1,092–1,274) |
| Prepared, Samantha | 15 | 982.2 | 149.4 | 0.1 | 91.4 | 1,227.2 (1,109–1,368) |

Generated trials repeated one synthetic question with a fresh offline Qwen3 1.7B CPU process per turn. All ten answers matched. The runner excluded one failed connection and restarted the host. Prepared trials used five short public clips and responded to any nonempty transcript. Median end to transcript was 1,122.3 ms for those clips.

Paired median savings with Kanti were 32.1 ms generated and 37.8 ms prepared in the voice stage. From speech end the savings were −6.0 ms (first in 2/5 pairs) and 67.7 ms (14/15). Independent column medians need not add. No acoustic timing, live microphone, provider latency or desktop action was measured.
