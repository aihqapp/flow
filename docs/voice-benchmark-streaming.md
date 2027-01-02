# Streaming replies and turn detection

[Voice benchmarks and shipping decisions](voice-benchmarks.md)

Streaming a plain-text reply saved **58.5 ms** in a Kanti-only delivery test.
Starting recognition before the end of a pause sometimes saved more, at the
cost of new cutoffs and changed transcripts. Even with continuous recognition,
**no valid first word event arrived within 150 ms**. These experiments did
not measure the [ADR 0002](adr/0002-floating-conversation.md) highlight goal.

## What the clocks measure

- The 300 public EDACC clips contain 5,258 reference words. The earlier
  development and validation subsets contain 80 and 220 clips respectively
  (1,148 and 4,110 words). They have been studied repeatedly. Speakers may
  overlap. Compare within a run and never pool repeated clips. Intervals are
  descriptive 95% paired clip bootstraps without speaker clustering or
  multiple comparison correction (4,000 resamples at `686b275`, 2,000 in
  later policy sweeps).
- Times are milliseconds from the last active 10 ms frame (RMS above 125
  in signed 16-bit audio). Noise or another speaker can move this boundary.
  An **early** gate ends the turn before that frame. A **complete** turn
  reaches it with nonempty text. Early and empty can overlap. Both count
  toward word error rate (WER, normalized word edits divided by reference
  words). Only complete turns qualify for latency. Exact counts follow
  each report's transcript check. Later logs sometimes flag zero-edit
  transcripts as inexact, so compare exact counts only within a study.
- Standard Flow used automatic Voice chat recording in a signed app with
  isolated fixture input, except in the accelerated comparison. Its gate
  starts recognition, aligned to the recording log. Experimental gates
  can wait for text while recognition runs during the pause. Parakeet
  Unified English Q8_0 used the interruption helper for experimental runs.
  Changing capture, padding and recognition route can also change WER.
- The first word includes transcript readiness, local Qwen3 1.7B CPU
  paraphrasing up to speech dispatch and muted player startup. Apple
  Samantha signals an upcoming word. Kanti Tiny estimates progress every
  40 ms. The later sweeps replayed the same timed tokens through Flow's
  `StreamingSpeechText` and `AskSpeaker` for both voices in alternating
  order, reusing results for identical transcripts within a clip. These
  software events exclude acoustic delay, UI scheduling, review, Send and
  external provider transport. The task tested neither intent nor answer
  correctness. No microphone or cloud inference was used.
- Positive savings mean earlier events. Calculate each difference on a
  common completed clip before taking the median. Each policy's own median
  includes a different mix of clips. A policy can win on paired turns and
  still have a slower overall median.

## Separating streaming from endpoint changes · `686b275`

Both the normal-speed and accelerated prototype trials used Kanti Tiny
only. The Apple comparisons below used a later build and a different design.

At normal speed the standard path waited for the full answer. The prototype
started a provisional decode at 520 ms of quiet with 380 ms of added silence
and used the 900/1200 rule described below. Resumed speech invalidated the
candidate. It streamed after punctuation following at least three words or
whitespace after seven, otherwise waiting for completion. Input lead silence
was 1.3 s standard and 0.5 s adaptive. Order alternated by clip.

| Normal speed | Edits | WER all / validation | Exact | Early / empty | Complete | First word median on own set | First word median / p95 on 247 pairs |
|---|---:|---:|---:|---:|---:|---:|---:|
| Standard, whole | 1,340 | 25.48% / 25.77% | 48 | 50 / 2 | 248 | 1,476 | 1,474 / 1,837 |
| Adaptive, streamed | 1,058 | 20.12% / 20.00% | 51 | 20 / 2 | 278 | 1,500 | 1,380 / 1,790 |

- The prototype saved 117 ms per pair (81–145), winning 163/247. It saved
  124 ms on 171 pairs with matching normalized words. Median text readiness
  moved from 1,084 to 1,014 ms. On 177 validation pairs the saving was
  81 ms despite separate medians of 1,470 and 1,506 ms.
- WER fell 5.36 points (2.8–8.3). Adaptive prevented 31 early cuts and
  introduced one. On all clips 48 improved and 40 worsened, with six exact
  matches lost and nine gained. On matched completions WER rose from
  17.33% to 17.86% (22 improved, 36 worsened).
- Whole and streamed delivery produced identical generated and joined
  speech text on 298/298 nonempty turns in each arm. Adaptive split 216
  replies and reached the word event before generation finished on 148.
  Three standard and four adaptive answers hit the token cap. Timing stopped
  at the first event. Ten additional muted playbacks completed, five split.
  Text equality leaves prosody, joins and safe partial delivery untested.
- **Delivery alone.** Reversing order every two standard transcripts gave
  203/248 wins for streaming, saving 58.5 ms (49–71), or 57 and 65 ms by
  order. From transcript to word the medians were 393 versus 335 ms. Adding
  prior recognition times gave 1,486 / 1,894 versus 1,424 / 1,637 ms
  (median / p95). All 298 text comparisons matched and 176 word events
  preceded generation completion.

### Earlier accelerated estimate

Both arms used the helper. Simulated level polling and retry timing differed
from normal recording. The normal-speed results supersede this estimate.

| Policy | Delivery | First word median / p95 on 255 pairs | Paired saving |
|---|---|---:|---:|
| Standard | Whole | 1,686 / 2,433 | — |
| Standard | Streamed | 1,610 / 2,168 | 72 |
| Adaptive | Whole | 1,518 / 2,057 | 282 |
| Adaptive | Streamed | 1,386 / 1,787 | 350 |

The combined estimate won 231/255 (saving interval 315–386 ms), saving
350 ms on 253 identical transcripts and 346 ms on 184 validation pairs.
The adaptive median on its 278 completions was 1,469 ms. Median gate time
rose from 920 to 970 ms while text readiness fell from 1,250 to 970 ms.
Recognition jobs rose from 311 to 426. Standard versus adaptive had 1,262
versus 1,058 edits (24.00% versus 20.12% WER, validation 24.18% versus
20.00%), 48 versus 51 exact, 40 versus 20 early and two empty each. The
3.88-point gain (1.9–6.1) included 20 improved and two worse clips, no
lost exact matches, 23 recovered cuts and three new ones. Both delivery
modes matched on all 298 nonempty answers per arm. Adaptive split 216
and delivered 189 word events before generation ended. Five standard and
four adaptive generations reached the 60-token limit.

## Two warm voices with standard streaming · `87794ce`

Five short clips ran four times each. Ten longer clips ran once each,
selected for at least 16 reference words and prior completion. Local
generation streamed directly to each warmed player in alternating voice
order. No endpoints were early. Ten of 30 pairs differed in transcript
or answer and were excluded below. Stage medians do not add to total medians.

| Sample | Voice | Matched | Pause | ASR | Generation to request | Voice startup | Total median / p95 | Before generation ended |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| All | Kanti | 20 | 981 | 104 | 270 | 49 | 1,433 / 1,722 | 6 |
| All | Samantha | 20 | 937 | 106 | 273 | 83 | 1,436 / 1,648 | 3 |
| Short | Kanti | 14 | 981 | 103 | 267 | 49 | 1,386 / 1,532 | 2 |
| Short | Samantha | 14 | 952 | 104 | 269 | 82 | 1,397 / 1,583 | 0 |
| Longer | Kanti | 6 | 963 | 154 | 350 | 49 | 1,610 / 1,762 | 4 |
| Longer | Samantha | 6 | 937 | 149 | 348 | 89 | 1,524 / 1,753 | 3 |

Kanti started sooner on 20/20 matched turns (34 ms paired advantage,
33 short and 38 longer). Kanti's median total savings across matched pairs
were 20 ms overall, 20 ms on short turns and −1 ms on longer turns.
It won 11/20, 8/14 and 3/6 pairs respectively. Including unmatched
turns, median / fastest totals were 1,456 / 1,325 for Kanti and
1,453 / 1,327 for Samantha.

## Reading the policy sweeps

The tables show all 300 clips per policy, with validation WER alongside.
Times are medians unless paired with p95. **K / S** gives Kanti then
Samantha. Startup runs from voice request to word event. Before counts
word events before generation ended. Paired columns compare with standard
Flow in the indicated run. Adaptive rules wait 1,200 ms for at most two
words, a likely continuation or a previous gap of at least 500 ms. Otherwise
they use the shorter hold. Hard 140 accepts the first 140 ms gap even if
text is empty. Nonempty 140 requires text. Replay continued beyond simulated
decisions so each policy could be scored without consulting future speech.

## Recognition during pauses · `87794ce`

Standard and adaptive ran at normal speed in alternating order. Adaptive
used the 520 ms provisional decode described above. Guarded rules shorten
the 900 ms hold only with four or more words, terminal punctuation and
no previous gap of 300 ms or more. **Early** rows are a separate accelerated
simulation starting at 240 ms of quiet with a warmed single worker, measured
job durations and padding to 900 ms of silence. Median last job duration
was 155 ms standard, 387 ms for 900/1200, 388 ms for 650/1200 and 703 ms
for Early 600.

| Policy | Edits | WER all / validation | Exact | Early / empty | Gate median / p95 | Text ready |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Flow | 1406 | 26.74% / 27.96% | 44 | 53 / 2 | 929 / 1091 | 1092 |
| 900/1200 | 1058 | 20.12% / 20.00% | 48 | 20 / 2 | 1160 / 1430 | 1163 |
| Guarded 750 | 1058 | 20.12% / 20.00% | 48 | 20 / 2 | 1160 / 1430 | 1163 |
| Guarded 650 | 1058 | 20.12% / 20.00% | 48 | 20 / 2 | 1160 / 1430 | 1163 |
| 650/1200 | 1067 | 20.29% / 20.10% | 48 | 23 / 2 | 1150 / 1430 | 1153 |
| Early 600 | 1090 | 20.73% / 20.61% | 48 | 27 / 2 | 1200 / 2150 | 1200 |
| Early 700 | 1065 | 20.25% / 20.10% | 48 | 24 / 2 | 1200 / 2150 | 1200 |
| Early 800 | 1063 | 20.22% / 20.00% | 48 | 21 / 2 | 1200 / 2150 | 1200 |
| Early 900 | 1058 | 20.12% / 20.00% | 48 | 19 / 2 | 1200 / 2150 | 1200 |

| Policy | Complete | Kanti median / p95 | Samantha median / p95 | Startup K / S | Before K / S |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flow | 245 | 1447 / 1650 | 1460 / 1656 | 45 / 57 | 120 / 99 |
| 900/1200 | 278 | 1488 / 1845 | 1508 / 1861 | 45 / 58 | 149 / 123 |
| Guarded 750 | 278 | 1488 / 1845 | 1508 / 1861 | 45 / 58 | 149 / 123 |
| Guarded 650 | 278 | 1488 / 1845 | 1508 / 1861 | 45 / 58 | 149 / 123 |
| 650/1200 | 275 | 1473 / 1845 | 1500 / 1861 | 45 / 58 | 146 / 121 |
| Early 600 | 271 | 1519 / 2618 | 1535 / 2643 | 45 / 58 | 144 / 119 |
| Early 700 | 274 | 1521 / 2618 | 1535 / 2643 | 45 / 58 | 146 / 121 |
| Early 800 | 277 | 1524 / 2618 | 1536 / 2643 | 45 / 58 | 148 / 122 |
| Early 900 | 279 | 1524 / 2618 | 1536 / 2643 | 45 / 58 | 150 / 124 |

| Policy | New / recovered cuts | Pairs | Gate saving | Word saving K / S | Validation pairs | Validation word saving K / S |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 900/1200 | 2 / 35 | 243 | -82 | 77 / 77 | 172 | 26 / 29 |
| Guarded 750 | 2 / 35 | 243 | -82 | 77 / 77 | 172 | 26 / 29 |
| Guarded 650 | 2 / 35 | 243 | -82 | 77 / 77 | 172 | 26 / 29 |
| 650/1200 | 4 / 34 | 241 | -74 | 106 / 108 | 171 | 36 / 39 |
| Early 600 | 9 / 35 | 236 | -115 | 42 / 49 | 169 | -79 / -79 |
| Early 700 | 6 / 35 | 239 | -116 | 34 / 40 | 171 | -90 / -91 |
| Early 800 | 3 / 35 | 242 | -120 | 33 / 33 | 172 | -95 / -94 |
| Early 900 | 2 / 36 | 243 | -124 | 24 / 24 | 172 | -95 / -94 |

The 650/1200 policy recovered 34 cuts but introduced four. It lost five
exact transcripts and gained nine. Of 241 pairs, 143 reached the word
earlier with each voice. Savings were 106 ms (43–147) and 108 ms (40–147),
or 135 ms each on 78 identical transcripts. The gate itself cost 74 ms.
The development subset saved 69 ms at the gate while validation lost
124 ms. On 171 validation pairs the word savings shrank to 36 ms (−39 to
130) and 39 ms (−34 to 130). Kanti's paired advantage over Samantha was
13 ms under every policy except Early 600 (12 ms), winning 236/245 standard
and 265/275 adaptive 650/1200 turns.

Across the five 60-clip EDACC groups the WER improvement varied.

| Group | Standard | 900/1200 | 650/1200 | Early 600 |
|---|---:|---:|---:|---:|
| Indian | 29.95% | 18.69% | 19.10% | 19.20% |
| Japanese | 27.61% | 25.28% | 25.28% | 26.63% |
| Russian | 30.87% | 23.04% | 23.04% | 23.13% |
| Spanish | 23.36% | 14.51% | 14.60% | 14.60% |
| US control | 22.51% | 20.26% | 20.61% | 21.47% |

## Rolling Parakeet recognition · `87794ce`

One worker repeatedly decoded the observed prefix without cached encoder
state, starting at 320 ms and updating at intervals of at least 480 ms.
After 20 ms of quiet it requested a fresh decode if needed, padding quiet
to 900 ms. Caught up and adaptive policies required text covering observed
activity. There were 4,231 jobs (272 ms median), two frame ticks at least
10 ms late and three standard service failures across two clips retried
successfully. The standard baseline was measured again.

| Policy | Edits | WER all / validation | Exact | Early / empty | Gate | Text median / p95 | Text <150 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Flow standard | 1298 | 24.69% / 25.11% | 43 | 46 / 2 | 940 | 1102 / 1282 | 0 |
| Hard 140 | 3500 | 66.57% / 67.81% | 9 | 226 / 67 | 143 | 143 / 144 | 74 |
| Nonempty draft 140 | 3156 | 60.02% / 62.04% | 10 | 205 / 2 | 142 | 142 / 144 | 93 |
| Caught up 140 | 2442 | 46.44% / 48.91% | 29 | 144 / 2 | 401 | 401 / 1092 | 0 |
| Caught up 500 | 1773 | 33.72% / 35.60% | 40 | 86 / 2 | 503 | 503 / 1222 | 0 |
| Adaptive 650/1200 | 1119 | 21.28% / 21.41% | 48 | 31 / 2 | 843 | 843 / 1303 | 0 |
| Adaptive 900/1200 | 1058 | 20.12% / 20.00% | 48 | 20 / 2 | 953 | 953 / 1313 | 0 |
| Caught up 900 | 1241 | 23.60% / 23.43% | 46 | 36 / 2 | 903 | 903 / 1313 | 0 |

| Policy | Complete | Kanti median / p95 | Samantha median / p95 | Startup K / S | Before K / S |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flow standard | 252 | 1453 / 1683 | 1465 / 1696 | 45 / 58 | 130 / 101 |
| Hard 140 | 74 | 468 / 547 | 482 / 572 | 44 / 58 | 22 / 15 |
| Nonempty draft 140 | 93 | 468 / 518 | 481 / 536 | 43 / 58 | 31 / 20 |
| Caught up 140 | 154 | 737 / 1557 | 753 / 1569 | 46 / 58 | 72 / 55 |
| Caught up 500 | 212 | 859 / 1643 | 869 / 1658 | 46 / 58 | 103 / 80 |
| Adaptive 650/1200 | 267 | 1242 / 1763 | 1258 / 1749 | 46 / 58 | 141 / 110 |
| Adaptive 900/1200 | 278 | 1371 / 1789 | 1382 / 1791 | 46 / 58 | 149 / 117 |
| Caught up 900 | 262 | 1254 / 1736 | 1265 / 1749 | 46 / 58 | 137 / 107 |

| Policy | Fewer / more edits | Exact lost / gained | Pairs | Text saving | Word saving K / S |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hard 140 | 7 / 237 | 34 / 0 | 74 | 921 | 935 / 931 |
| Nonempty draft 140 | 9 / 227 | 33 / 0 | 92 | 931 | 940 / 934 |
| Caught up 140 | 16 / 126 | 17 / 3 | 152 | 697 | 702 / 706 |
| Caught up 500 | 24 / 80 | 7 / 4 | 206 | 531 | 537 / 539 |
| Adaptive 650/1200 | 44 / 45 | 5 / 10 | 240 | 359 | 359 / 359 |
| Adaptive 900/1200 | 44 / 41 | 5 / 10 | 251 | 121 | 121 / 120 |
| Caught up 900 | 36 / 45 | 5 / 8 | 246 | 180 | 179 / 179 |

At the final 140 ms checkpoint 298 drafts arrived within 150 ms. **Zero
covered the final active frame.** Median missing audio was 480 ms. Only
19 matched the reference and 73 matched the guarded endpoint. There were
579 earlier nonempty checkpoints that could have required withdrawal.

Rolling 650/1200 recovered 27 cuts and added 12. It lost five exact
transcripts and gained ten. On 240 pairs the gate saved 214 ms (50–240)
and the first word saved 359 ms for both voices (Kanti 243–384, Samantha
235–386). On 172 validation pairs gate savings fell to 25 ms (−133 to 225)
and word savings to 220 / 215 ms. Rolling 900/1200 recovered 27 cuts with
only one new cut. Its 179 validation pairs lost 103 ms at the gate but
saved 91 / 83 ms to first word.

## Stateful Nemotron recognition

A separate `transcribe.cpp` run (`e5570b1e`) used
[Nemotron Speech Streaming English 0.6B Q8_0](https://huggingface.co/handy-computer/nemotron-speech-streaming-en-0.6b-gguf/tree/7df420cc3fb915a3b334560dac712af44fc41ef5)
with zero encoder lookahead, one warmup clip, state reset between clips
and each 16 kHz frame fed once. Fixed and adaptive policies require
nonempty text. The punctuation shortcut reduces 650 to 140 ms for at least
four words ending in terminal punctuation and stable for 100 ms. Full clip
flush waits through 1.5 s of trailing silence and serves only as a diagnostic.
Comparisons reuse the rolling study's standard Flow baseline. Model,
runtime and machine load all changed.

| Policy | Edits | WER all / validation | Exact | Early / empty | Gate | Gate p95 | Gate <150 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Hard 140 | 3657 | 69.55% / 70.73% | 6 | 226 / 93 | 142 | 171 | 46 |
| Nonempty 140 | 3285 | 62.48% / 64.21% | 7 | 196 / 13 | 142 | 171 | 61 |
| Fixed 300 | 2730 | 51.92% / 54.40% | 12 | 145 / 13 | 302 | 330 | 0 |
| Fixed 500 | 2168 | 41.23% / 42.85% | 16 | 98 / 13 | 502 | 530 | 0 |
| Punctuation shortcut | 1560 | 29.67% / 29.78% | 19 | 45 / 13 | 665 | 1220 | 4 |
| Adaptive 650/1200 | 1528 | 29.06% / 29.00% | 19 | 41 / 13 | 667 | 1220 | 0 |
| Adaptive 900/1200 | 1422 | 27.04% / 26.59% | 20 | 23 / 13 | 923 | 1225 | 0 |
| Fixed 900 | 1582 | 30.09% / 29.71% | 19 | 35 / 13 | 902 | 930 | 0 |
| Fixed 1200 | 1334 | 25.37% / 24.84% | 21 | 14 / 13 | 1202 | 1230 | 0 |
| Full clip flush | 1238 | 23.55% / 22.60% | 21 | 0 / 13 | 1529 | 1557 | 0 |

| Policy | Complete | Kanti median / p95 | Samantha median / p95 | Startup K / S | Before K / S |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hard 140 | 69 | 475 / 561 | 487 / 566 | 45 / 56 | 19 / 14 |
| Nonempty 140 | 91 | 473 / 544 | 483 / 557 | 45 / 56 | 26 / 17 |
| Fixed 300 | 142 | 639 / 722 | 653 / 734 | 45 / 58 | 50 / 38 |
| Fixed 500 | 189 | 844 / 932 | 856 / 942 | 46 / 57 | 77 / 66 |
| Punctuation shortcut | 242 | 1035 / 1633 | 1041 / 1637 | 46 / 56 | 117 / 101 |
| Adaptive 650/1200 | 246 | 1042 / 1633 | 1051 / 1637 | 46 / 56 | 121 / 105 |
| Adaptive 900/1200 | 264 | 1313 / 1635 | 1329 / 1645 | 46 / 56 | 136 / 117 |
| Fixed 900 | 252 | 1257 / 1354 | 1268 / 1361 | 46 / 57 | 126 / 108 |
| Fixed 1200 | 273 | 1559 / 1643 | 1571 / 1653 | 46 / 57 | 141 / 121 |

| Policy | Fewer / more edits | Exact lost / gained | Pairs | Gate saving | Word saving K / S |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hard 140 | 9 / 262 | 37 / 0 | 69 | 770 | 929 / 931 |
| Nonempty 140 | 12 / 247 | 36 / 0 | 90 | 784 | 932 / 933 |
| Fixed 300 | 22 / 217 | 31 / 0 | 141 | 626 | 784 / 785 |
| Fixed 500 | 23 / 188 | 27 / 0 | 185 | 432 | 592 / 590 |
| Punctuation shortcut | 39 / 157 | 26 / 2 | 219 | 252 | 411 / 411 |
| Adaptive 650/1200 | 40 / 155 | 26 / 2 | 223 | 251 | 403 / 407 |
| Adaptive 900/1200 | 41 / 147 | 25 / 2 | 240 | -17 | 132 / 134 |
| Fixed 900 | 35 / 154 | 25 / 1 | 236 | 33 | 193 / 195 |
| Fixed 1200 | 48 / 144 | 25 / 3 | 241 | -268 | -105 / -103 |

Of 300 clips, 285 had a partial before the end. At the final 140 ms check,
203 nonempty drafts arrived within 150 ms. Eight matched the reference and
91 matched the full clip output. There were 542 earlier nonempty checkpoints.
Build activity prompted 173 reruns before speech replay. Even then 71,274
of 244,866 ticks finished at least 10 ms late (41 ms median per-clip peak).

Stateful 650/1200 saved 251 ms to the gate and 403 / 407 ms to the first
word on 223 pairs. WER rose by 4.37 points (0.9–7.8) against prior standard,
with 26 exact transcripts lost and two gained. Even fixed 1200 had higher
overall WER than standard and delayed both voices. Full clip flush completed
287 turns and missed 13. These results leave both accurate early commitment and
physical playback latency unresolved.
