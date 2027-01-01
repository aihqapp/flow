# Computer Use plan results

**29 December 2026 · macOS · Isolated fixtures and disposable live windows**

[ADR 0001](adr/0001-computer-use-plans.md) · [Acceptance criteria](computer-use-acceptance.md) · [Implementation contract](computer-use-implementation.md) · [Build and test](../README.md#development)

**The personal plan build is installed and verified on one Mac.** All 27 isolated groups passed. The installed helpers completed two Practice presses with one review. The earlier planner comparison verified 15 of 16 requests with Codex selected. Cold startup takes several seconds, the live samples are small and approvals were immediate. Human speed remains unmeasured.

## Local-first update on 29 December

The installed personal build now starts with the selected CLI available on demand. **Task tools → AI settings** saves a different choice for Computer Use. The [reviewed task editor guide](computer-use.md#reviewed-task-editor) covers the new draft, review and optional microphone controls.

The signed update preserved the app and five component identities. The relaunched app reported its native controller and macOS permissions ready. Its selected CLI was Codex. On the installed helpers the [Practice test](../desktop/tests/live-tasks.sh) discovered a disposable CLI with the same name. It verified Blue followed by Green after one approval. A less literal request offered the configured planner. Declining left the counter unchanged. The disposable CLI was never invoked.

All 27 acceptance groups passed with 148 tagged Rust tests, 27 browser checks and six benchmark rule checks. These are correctness checks. Earlier speed comparisons below predate this UI update. Manual input stopped some broader tests, which passed on rerun with takeover detection enabled. A scripted microphone peer verified that finishing a recording creates an editable draft. Tests used a fake credential store, simulated HTTPS responses and a loopback server. No live provider, real API key or microphone was used to verify this update. The credential filter cannot identify every unlabelled secret. Check the disclosure before sharing.

The two evaluation configurations shared `target/debug/flow` and needed separate runs. A concurrent check replaced the helper with the standard build and produced mismatched protocol errors. With separate runs the personal suite passed 344 tests. The standard suite covered 183 passing tests including a rerun of the interrupted group. Each configuration skipped 16 opt-in cases. Both Swift suites passed. Both staged integration suites passed 372 checks with nine skipped in each. The exported source verified with all 165 fixture audio files. The installed Practice test emitted a macOS sandbox extension warning for its temporary bundle link and completed all assertions.

### Standards

The review against `d120cfd` and nonignored new files found that session checks could consult a real profile in a fixture. The desktop adapter now owns provider checks. The routing contract and earlier installation record distinguish the previous offline default. Two maintainability findings were addressed by centralizing planner decoding in Rust and storing one Swift configuration value separate from permissions.

### Spec

Spoken credential labels such as “API key” could reach sharing. Filtering now covers spaced, punctuated and hyphenated forms in goals and control labels. The settings editor remains visible while Keychain responds so a failure has somewhere to appear. Delayed CLI discovery no longer stops a local task that began without an AI destination. A subsequent provider change still stops a task bound to the prior CLI.

The standards review found four issues, led by profile access in the session. The specification review found three, led by credential disclosure. All seven were addressed.

## Personal build integration on 29 December

The installed workspace uses one approval per routine plan for Flow Tasks, Buttons and the browser. Replaying a goal still creates a new task. There is no Classic selector or fallback in this workspace. **Approve each action** changes only the review frequency. Sharing, changed plans and sensitive effects retain their separate checks. The initial installation started offline. The [local-first update](computer-use.md#when-flow-uses-ai) makes the selected CLI available when needed.

The app and its five signed components matched the previous designated requirements. The installed bundle matched the new build, launched from the existing location and answered its local API. The helper reported a compatible CLI and a working controller. macOS reported Accessibility and Microphone ready. This check did not record audio, exercise a paid provider or change any macOS grant.

The [live Practice check](../desktop/tests/live-tasks.sh) ran against the installed helpers with an isolated profile. The test checked both increment controls, distinct visible counts, press order and reset through Accessibility. The Swift model then submitted “Click Blue, then click Green” to a fresh Practice window. The count stayed at zero until the single plan approval. Both receipts were verified. Independent readback showed a total of two in the requested order. The test approved the synthetic plan programmatically. Human review time and physical voice input remain unmeasured.

The installed workspace was built with Command Line Tools, which omit Apple Intelligence in this configuration. This personal upgrade does not establish readiness for a general rollout. The cold-cache and Codex comparisons below predate the installation.

## Standards

Review against the merge base `d120cfd` and nonignored new files identified a change to screenshot consent when editing a local model in the standard build. The reset now applies only in the plan build. Two maintainability findings led to a shared task operation type for the Swift request and decoder selection, and one method to clear per-task permissions.

## Spec

The most serious issue was missing guidance after an unexpected helper exit. Flow now warns about possible held input and partial effects and suppresses Undo when cleanup is uncertain. A forced exit after approval, malformed responses and pre-input rejections have distinct fixture coverage.

The recommended Practice example initially lacked independently verifiable counters. Its controls now expose reciprocal increment relationships to their actual accessible buttons. The live test also revealed that a directly launched target can lack an AppKit launch date. Flow uses the kernel process start time in that case and still rejects an unknown lifetime. No app name, route or position grants permission. Finally, a switch already at the requested value now returns its name and state without a click.

The standards review recorded one behavior discrepancy and two maintainability findings, led by the standard build consent reset. The specification review recorded three findings, led by unconfirmed input cleanup. All six were addressed.

## What can run

- **Flow Tasks and Buttons** share the [Rust session](../src/computer/plan/session.rs). A complete recognized command bypasses providers. Less literal requests in Flow Tasks may use one consented proposal and one bounded repair. Buttons stays local. Mode changes pause pending work and require fresh review. Sensitive effects require their own confirmation. A cancelled or uncertain input is never automatically replayed.
- **Native** binds the selected window and observable controls. Supported examples include reading a switch, reviewing a desired value, selecting an exposed tab or tool and drawing a centered 80-point square on an eligible empty canvas with a verified rectangle tool. The counted press requires an actual AX press on an increment arrow with independently corroborated parent state. A scroll arrow can provide input-only delivery for explicit independent presses. Generic buttons with unknown consequences hand off, even if the label looks harmless.
- **App switching** requires per-task opt-in and a local “Switch to” instruction. Only a uniquely identified visible standard window in a running app qualifies. The destination gets its own review and independent focus verification. Further input needs fresh approval in the new scope. A verified focus change adds a separate Undo entry. Fields, websites and arbitrary side effects have no general inverse.
- **Browser** uses a private disposable page. It can navigate to a reviewed public URL, follow an independently resolved link, scroll and read scoped content. The observer remains active while paused. Resume retires an outstanding observation and starts a fresh review without replaying prior input. A changed document or tab blocks resume.
- **Browser approval** can include exact same-origin addresses shown for later named links. The adapter follows a link only after finding its exact, unique live destination. A different URL or an OCR-only label needs fresh review. A blank tab can open an explicitly reviewed public address before the user decides whether to share the remaining goal and limited controls with a planner.
- **Browser drawing** requires an independently verified operation. A page can load the [SVG editor](../src/computer/browser/editor/rectangle.js) or [bitmap editor](../src/computer/browser/editor/raster.js) under a browser-enforced script hash. The [guard](../src/computer/browser/vector.js) checks a unique fully visible empty surface, active tool, transform and pointer delivery. Bitmap drawing also needs local vision and agreement between the entire backing store and the rendered pixels. The editor receives a bounded drag, and Flow verifies the complete result. The draft stays in the tab and is unsaved. Unknown handlers stay blocked.
- **Browser forms** support two explicit local commands. “Draft Subject with Hello” holds text in isolated memory, without editing the page. “Submit Subject with Hello” requires specific confirmation of the value, field name and URL. Only a single eligible empty field in a same-origin public HTTPS POST form qualifies. The request omits credentials and refuses redirects. Verification requires both an independent browser network event and a matching, fresh JSON receipt for that field and value. No automatic retry. Unknown handlers and arbitrary forms still hand off.
- **Local vision** defaults off. It can check otherwise missing labels, state or a supported icon. The current operation must be established independently. Before input the adapter checks the final frame's age separately from total lookup time. No local capture goes to a planner.
- **Optional planner layout** needs its own opt-in and sharing decision. The first proposal can include one [locally rendered diagram](../src/bin/control/layout.rs) of already shared native control names and positions. The renderer receives no screen pixels. Incomplete, sparse or protected windows withhold it. Browser, Buttons, offline commands and repairs send no images.
- **Plan review** is the default in the personal build. Per-action review changes the approval frequency in the same engine. Classic controls are unavailable there. Unsupported commands and unversioned task messages cannot fall back to a different executor. The earlier comparisons below retain their original baselines.

## Recognition, planning and drawing retest on 29 December

**On the same 15 requests, verified completions rose from 10 to 14.** One additional two-choice native read also passed, bringing the revised total to 15 of 16 with Codex selected. Flow stopped on the browser canvas with an unknown handler in both builds. A separate vision-off control stopped before drawing. Treat a stop as a noncompletion even if stopping was correct.

The baseline is the frozen internal build immediately before these changes. The earlier Classic comparison below answers a different question. Both builds used the same planner settings, fresh profiles, immediate scripted decisions and the [same timing boundaries](#what-was-timed). All times include the independent window check. Medians include successful requests only. The sample is too small to estimate a population success rate or establish a general latency advantage.

| Task | Earlier verified, seconds | Revised verified, seconds | Codex calls per attempt, earlier → revised |
|---|---:|---:|---:|
| Native click | 1/1 · 0.393 | 1/1 · 0.382 | 0 → 0 |
| Native square | 1/1 · 0.536 | 1/1 · 0.502 | 0 → 0 |
| Native explicit settings route | 1/1 · 0.457 | 1/1 · 0.444 | 0 → 0 |
| Native read behind one eligible tab | 0/2 · — | 2/2 · 0.549 | 1 → 0 |
| Native read with two possible tabs | 1/1 · 19.240 | 2/2 · 7.635 | 2 → 1 |
| Browser click | 1/1 · 0.780 | 1/1 · 0.967 | 0 → 0 |
| Browser explicit settings, off | 1/1 · 0.786 | 1/1 · 0.768 | 0 → 0 |
| Browser explicit settings, on | 1/1 · 0.807 | 1/1 · 0.788 | 0 → 0 |
| Browser indirect read of visible switch | 1/1 · 7.937 | 1/1 · 0.768 | 1 → 0 |
| Browser read through a link | 1/1 · 9.690 | 1/1 · 6.904 | 1 → 1 |
| Browser SVG square | 1/1 · 0.782 | 1/1 · 0.785 | 0 → 0 |
| Browser bitmap, 320 × 220 | 0/1 · — | 1/1 · 0.875 | 0 → 0 |
| Browser bitmap, changed name and 380 × 248 | 0/1 · — | 1/1 · 0.823 | 0 → 0 |
| Browser canvas, unknown handler | 0/1 · — | 0/1 · — | 0 → 0 |

**Where time went.** With two possible native tabs, the planner took 16.746 s across two calls before the change and 8.004 s and 6.114 s in the two revised trials. The median fell to 7.059 s. The exact read stayed local. The smaller navigation schema used 316 bytes instead of 7,538. The browser read through a link still needed a call, which took 8.898 s earlier and 6.148 s now. Provider variation is included. Browser click and SVG completion were slower in these single samples.

**What was approved.** A single visible route can be proposed locally. A newly revealed child panel outside that grant still required a second review in both native discovery cases. A different browser destination also required fresh review. No sensitive action was covered by an ordinary plan grant. Sharing consent was counted separately. The two earlier one-route reads stopped after the first action. Neither gets speed credit.

**Bitmap scope.** The two new positive cases used the same [page-owned editor and browser policy](computer-use-implementation.md#browser-bitmap-evidence), with one plan approval each. Flow checked the selected rectangle tool, pointer path and full rendered and stored pixels before and after the gesture. The original generic canvas provided no evidence of its handler's effect. Its event log had no draw start or completion. An arbitrary app can attach unrelated effects to the same pixels. Flow cannot safely discover those by trying a drag.

### Empty and reused recognition caches

Each trial used a fresh helper. Cold profiles started with an empty OS model cache. Warm profiles shared only the disposable model cache after an unscored priming run. These read and navigation trials required no planner. The clock includes model preparation and the independent visual check.

| Surface and cache | Earlier verified, median | Revised verified, median |
|---|---:|---:|
| Native switch, empty model cache | 4/5 · 3,836 ms | 5/5 · 3,620 ms |
| Native switch, reused model cache | 2/3 · 558 ms | 3/3 · 484 ms |
| Browser link, empty model cache | 5/5 · 4,265 ms | 3/5 · 4,064 ms |
| Browser link, reused model cache | 3/3 · 959 ms | 3/3 · 894 ms |
| Browser link, paired empty model cache | 4/5 · 4,114 ms | 5/5 · 4,064 ms |

The first cold browser series had two manual takeover interruptions on the revision. Both stopped on the original page before following the visual link. A separate five-pair follow-up alternated which build ran first. The earlier build reported one uncertain input and stopped. All five revised follow-up trials verified. Across both series the earlier build completed 9/10 and the revision completed 8/10. These trials do not establish an improvement in cold browser completion. They showed no incorrect destination or false success.

Flow prepared an address for the selected window during synthetic OCR and rechecked the owner, display, geometry and scale before using it. It overlapped fresh Accessibility checks with capture and recognition. The real lookup still has 150 ms and the last frame must still be at most 100 ms old at dispatch. Accurate recognition stayed enabled. In a development comparison the older recognition revision read 18/24 synthetic samples correctly, versus 24/24 for the retained revision. A faster setting also misread a label. The empty cache still costs about 3.4 seconds to initialize.

A diagnostic run recorded a change of active application during preparation. The guard interrupted that attempt. Independent verification now avoids activating a second app. Two early test sessions also overlapped for about five seconds and created two temporary displays. Both sessions stopped, both displays were removed, and those runs were excluded. Subsequent trials used an exclusive lock and verified display removal. These observations cannot identify the cause of every historical stop.

### Earlier recognition and planning review

Separate reviewers compared the merge base `d120cfd`, tracked changes and new files against the repository requirements, ADR 0001 and the requested speed and accuracy improvements. Findings overlap between reviews.

#### Standards

The main finding was a mismatch between the filtered text and the optional layout shared with the planner. Both now use the same eligible controls and omissions. Unsupported controls are filtered out. A second link must be proven when it appears. The browser code also names editor presence explicitly and represents bitmap capability with a typed field.

#### Spec

A new switch could appear while a proposed child selection awaited review. The executor now rechecks the entire panel before review and dispatch and retires stale proposals. Other fixes align the two-link route, limit layout disclosure, reject OCR state that contradicts Accessibility and check frame age again after hit testing.

Standards review recorded zero direct rule violations, three correctness findings and two maintainability judgments. The worst was inconsistent disclosure. Specification review recorded five findings and no scope additions. The worst was stale authority to select a child panel. All listed findings were addressed.

## Earlier live comparison on 29 December

**The biggest measured gain came from avoiding unnecessary model calls.** The comparison used a release build of the internal plan runner frozen before this round and the updated internal build, with Codex selected on both. The older runner requested a proposal for each of the six polite commands. The updated parser handled all six locally. The drawing handoff is a failure to complete. Times on failed attempts measure the stop and earn no speed credit.

| Task, one attempt per build | Before, seconds and outcome | Updated, seconds and outcome | Independent check included in updated time | Updated approvals |
|---|---|---|---:|---:|
| Native click | 12.47 clarification | 0.326 verified | 181 ms | 1 |
| Native settings | 25.47 verified | 0.370 verified | 178 ms | 1 |
| Native square | 18.34 clarification | 0.507 verified | 177 ms | 1 |
| Chrome click | 13.86 clarification | 0.861 verified | 257 ms | 2 |
| Chrome settings | 13.64 manual input stop | 0.657 verified | 191 ms | 1 |
| Chrome bitmap square | 12.89 clarification | 0.646 blocked | 236 ms | 1 for opening the page |

The click link's actual address differed from the one shown during review. The second approval covered that change. A separate compatible vector editor completed the square in 0.652 s with one review. The application received the pointer events and created the rectangle. This does not establish support for arbitrary web drawing tools.

An earlier live Classic run completed two of the six, a Chrome click in 25.05 s and a Chrome settings check in 31.85 s. Those timings are historical. Only the internal build was frozen and rerun against the changes in this round.

**Two indirect questions exercised the signed-in Codex CLI.** When the native setting was hidden, the first plan revealed an unexpected panel. A reviewed repair followed. The total was 20.22 s, including 17.49 s for two planner calls and 0.47 s for the external screen check. Chrome read the setting after opening the requested page in 7.62 s, including 6.98 s for one call and 0.22 s for the screen check. Both answers matched the independent switch state. The earlier build stopped on manual input on both. Two development runs of the updated browser question also stopped for manual input. Provider latency varies and these samples cannot estimate model reliability.

### Paired local commands

**21/33 correct before and 30/33 after.** Each row used three pairs in alternating build order with providers off. The median includes the independent check. A dash means there were no correct completions. Native drawing slowed by 64 ms with the extra visibility and routing checks. Browser settings used one routine approval, down from three. Approvals were immediate so their human cost is absent.

| Task | Before correct | Updated correct | Median before → updated, ms |
|---|---:|---:|---:|
| Native click | 3 | 3 | 336 → 337 |
| Native settings | 3 | 3 | 353 → 343 |
| Native square | 3 | 3 | 419 → 482 |
| Native direct read | 3 | 3 | 278 → 293 |
| Native missing switch label | 0 | 3 | — → 504 |
| Browser click | 3 | 3 | 657 → 660 |
| Browser settings, off | 3 | 3 | 669 → 678 |
| Browser settings, on | 3 | 3 | 669 → 665 |
| Browser bitmap square | 0 | 0 | — → — |
| Browser compatible vector square | 0 | 3 | — → 638 |
| Browser missing link label | 0 | 3 | — → 839 |

Eight additional runs changed the fixture's window title, control labels, paths and drawing-surface label. All eight passed. An uninstrumented release replay completed the same six supported cases and blocked the bitmap case. No unrelated or duplicate effects appeared in the independent logs.

### Local recognition startup

The three paired sparse trials above used a warmed system model cache. Two additional repetitions per surface and five empty-cache trials per surface tested variability. Every trial used a fresh helper and disposable profile. Medians below include only correct completions. The warm totals include those three paired trials.

| Surface | Warm, correct and median | Cold, correct and median | Other attempts |
|---|---|---|---|
| Native switch | 5/5 · 516 ms | 1/5 · 3,945 ms | One lookup expired. Three controller requests failed during preparation. |
| Browser link | 4/5 · 849 ms | 3/5 · 4,008 ms | The takeover guard detected manual input in one warm and two cold trials. |

An additional diagnostic controller with error logging completed five cold native reads. It did not reproduce the three preparation errors. Those diagnostic successes are excluded from the measured build's score. Those trials did not identify a cause for the preparation errors. Do not count abstentions as correct completions.

The native controller combines a new AX snapshot with a scoped switch read. Once the image arrives, a second AX tree check runs alongside OCR. A change to control identity, tree contents, numeric state, focus or visibility can stop the read. Initializing the local model on synthetic text is timed separately from the real lookup and remains in the end-to-end total. No cold-start allowance extends a real capture or input deadline.

### What was timed

Disposable AppKit windows ran on a temporary display to keep the fully covered primary surface ineligible. Chrome used fresh profiles and loopback content. No personal windows, microphone, screenshots or raw pixels went to the provider. Only synthetic text and limited control metadata were eligible for sharing. Production takeover, privacy, confidence, visibility, 150 ms lookup and 100 ms dispatch-age checks remained active.

The clock started at protocol submission, after target selection for native tasks and before browser launch. It included scripted reviews, any planner calls, execution, local verification and an independent visual check of the selected window. The external checker used capture, text recognition and geometry. The browser stayed open for inspection before teardown. A correct trial required a successful terminal result, the exact expected effect and independent evidence. App counters and event order disambiguated the rendered digit 1, which OCR read as a capital I. Drawing required exact object geometry and a full-surface pixel check. A read also required the returned state and an unchanged setting. Application launch for native targets, typing, speech, thinking time, human review and teardown were outside the clock.

## How to reproduce

Run the [development checks](../README.md#development) on macOS. The following commands use local fixtures. The comparison scripts require the baseline commit and cached build dependencies.

```sh
python3 scripts/plan-acceptance.py
python3 scripts/plan-compare.py --base d120cfd --runs 100 --pairs 10
python3 scripts/plan-compare.py --paired-only --runs 500
python3 scripts/plan-browser-benchmark.py --base d120cfd --runs 100
python3 scripts/plan-browser-benchmark.py --paired-only --runs 1000
cargo test --locked --test plan_recognition -- --nocapture
```

[Plan comparison](../scripts/plan-compare.py) builds frozen copies of the baseline and working source. It rotates the original, candidate and candidate with vision enabled. Only disposable sources substitute a constant physical input count and pin browser launch to the [private pipe fixture](../scripts/plan-browser-benchmark.py) or an absent executable. There is no shipping switch to ignore takeover. The [counter fixture](../scripts/plan-benchmark.py) checks the complete ordered trace against independent counters. The browser peer checks every destination. The disposable build skips the crash reporter grace period only after the simulated child exits, outside both timing windows. No wait or check inside a measured interval is removed by the harness. The [provider fixtures](../scripts/plan-provider-fixtures.py) supply deterministic replies through an isolated CLI and loopback HTTP server.

Every trial starts a new helper and temporary home. Clocks use monotonic time. Approval time starts at the first execution decision and includes later immediate decisions. Submission time includes preparation, scripted planning and review exchange. Browser timing stops at confirmed progress before teardown, with the terminal event and trace checked separately. Statistics are median and nearest-rank p95 in milliseconds for correct trials. Accuracy includes every attempt. Early comparisons shared a development machine with other builds. During the dedicated browser comparison other project builds were idle. Small sub-millisecond differences are sensitive to scheduling.

For the second native comparison, build each release helper in a different directory, preserving the regular takeover checks. Run the following for each helper with `VERSION` set to 1 for the baseline or 2 for the plan build. The fixture replaces the application controller. No events are sent to the Mac.

```sh
python3 scripts/plan-benchmark.py "$HELPER" "$VERSION" 100 tasks
python3 scripts/plan-benchmark.py "$HELPER" "$VERSION" 100 buttons
python3 scripts/plan-benchmark.py "$PLAN_HELPER" 2 100 delivery
python3 scripts/plan-provider-fixtures.py "$BASE_HELPER" "$PLAN_HELPER" 10
```

## Speed and accuracy

### Structured browser integration check on 29 December

**4,000/4,000 correct.** Every pair had identical browser commands and one approval. Each length used 1,000 pairs. All four changes were below the strict 5% threshold. The fixture supplies immediate structured evidence and runs with no concurrent project builds. It measures the cost of permitting vision when OCR is unnecessary.

| Steps | Vision off median / p95 ms | Vision allowed median / p95 ms | Median change | p95 change |
|---|---:|---:|---:|---:|
| 1 | 0.702937 / 0.755209 | 0.704145 / 0.759083 | +0.1719% | +0.5130% |
| 5 | 2.438250 / 2.664584 | 2.436396 / 2.666583 | −0.0760% | +0.0750% |

### Earlier browser visual overhead check on 28 December

**Passed on the structured browser fixture.** The check required strictly less than 5% overhead for both median and p95 at each sequence length, one plan decision, identical CDP method order, exact ordered destinations and a verified receipt per step. All 4,000 attempts passed, with zero missing, extra or misdirected navigation events. Each row includes 1,000 fresh helpers per setting. Order alternated within pairs. No outliers were discarded.

| Steps | Correct off / on | Approval to verification with vision off, median / p95 ms | With vision allowed, median / p95 ms | Change in median | Change in p95 |
|---|---|---|---|---:|---:|
| 1 | 1,000 / 1,000 | 0.686709 / 0.727750 | 0.685479 / 0.729750 | −0.1791% | +0.2748% |
| 5 | 1,000 / 1,000 | 2.374187 / 2.444541 | 2.374479 / 2.457375 | +0.0123% | +0.5250% |

Including helper preparation, median / p95 was 25.96 / 27.02 ms off and 25.87 / 26.97 ms on for one step. Five steps took 27.05 / 27.96 ms off and 27.09 / 28.10 ms on. Small differences at this scale can reflect scheduling. The maximum measured p95 increase was 0.012834 ms.

A named destination needs no visual lookup. The runner uses the initial observation or previous verified readback to prepare its review. It still obtains a fresh observation before each dispatch and checks the new page after it. The two-step regression test requires five observations instead of seven. The browser loads the [clip guard](../src/computer/browser/clip.js) only for a sparse candidate. Named targets have zero visual captures or animation scans. A separate preflight pauses twice after the first navigation and requires fresh review before the second.

The peer supplies immediate browser replies. It exercises the release helper and private pipe without running a website or the JavaScript engine. The [separate JavaScript tests](../src/computer/browser/planned/guard.test.js) execute the actual page guards in an isolated VM. The timing result applies to allowing vision when structured evidence suffices. It does not establish capture or OCR speed when pixels are required.

### Fresh comparison with the released browser runner

The same peer ran a fresh release build of `d120cfd` for 100 trials at each length. Both sets were 100/100 correct. The new figures use all 1,000 trials per length with vision permitted above. The baseline ran separately, alongside build checks. The comparison measures orchestration with immediate replies. The older runner has a fixed 300 ms wait per navigation. The plan runner checks immediately and waits while a condition is pending. Real loading, reading and human decision times remain outside this comparison.

| Navigations | Reviews old → plan | Approval to verification old → plan, median / p95 ms | Submission to verification old → plan, median / p95 ms |
|---|---|---|---|
| 1 | 1 → 1 | 304.76 / 310.83 → 0.685 / 0.730 | 330.06 / 350.44 → 25.87 / 26.97 |
| 5 | 5 → 1 | 1,525.84 / 1,545.82 → 2.374 / 2.457 | 1,551.99 / 1,589.46 → 27.09 / 28.10 |

### Fresh native counter comparison

The older runner and both plan settings executed 100 trials per row and setting. Every trial emitted the exact requested press order and increased each intended counter once. The fixed input counts isolate the controller exchange. The baseline runner checks less evidence itself, so the independent fixture checks effect accuracy for all versions.

| Presses | Reviews old → plan | Old median / p95 ms | Plan off median / p95 ms | Plan on median / p95 ms |
|---|---|---|---|---|
| 1 | 1 → 1 | 251.671 / 256.512 | 1.083 / 2.209 | 1.176 / 2.907 |
| 5 | 5 → 1 | 1,375.284 / 1,390.322 | 2.165 / 2.334 | 2.163 / 2.503 |

The concurrent 100-trial run exceeded the native overhead budget. One-step p95 increased by 31.6% and five-step p95 by 7.2%. Builds overlapped the one-step run and other tests shared the machine. Keep that result separate from the follow-up pairs. Both timings measure approval to verification.

The follow-up alternated adjacent plan trials with vision disabled and enabled. It used 500 pairs per length, after the main builds finished. Other fixture comparisons overlapped part of the run. Every one of 2,000 trials matched all effects, made zero provider requests and needed one approval. Ratios use unrounded times. The larger sample passed both limits. The difference between samples does not establish a causal explanation or guarantee the same tail latency under load.

| Presses | Off median / p95 ms | On median / p95 ms | Change in median | Change in p95 |
|---|---|---|---:|---:|
| 1 | 0.918 / 0.990 | 0.915 / 0.992 | −0.3925% | +0.1178% |
| 5 | 2.108 / 2.268 | 2.121 / 2.274 | +0.6287% | +0.2738% |

### Earlier release helpers with takeover checks

Native runs used the unmodified baseline at `d120cfd` and the earlier plan helper with the same synthetic button structure. The two sets ran separately. The baseline can acknowledge a button without verifying the count. The fixture demanded the right effect from both versions. Each successful sequence delivered all requested presses in order and incremented each required counter exactly once.

| Surface | Steps | Correct, old → plan | Reviews | Approval to result, old → plan, median / p95 ms | Submit to result, old → plan, median / p95 ms |
|---|---:|---|---|---|---|
| Flow Tasks | 1 | 100/100 → 100/100 | 1 → 1 | 266.61 / 273.91 → 23.05 / 32.47 | 346.94 / 367.93 → 67.75 / 94.79 |
| Flow Tasks | 5 | 100/100 → 100/100 | 5 → 1 | 1,370.43 / 1,385.73 → 18.16 / 20.62 | 1,451.55 / 1,471.37 → 50.48 / 57.74 |
| Buttons | 1 | 100/100 → 100/100 | 1 → 1 | 77.64 / 88.95 → 16.54 / 24.53 | 166.82 / 194.01 → 47.98 / 57.44 |
| Buttons | 5 | 100/100 → 100/100 | 5 → 1 | 465.14 / 482.14 → 17.69 / 25.36 | 543.86 / 568.43 → 48.97 / 57.55 |

Each row is a separate sample. The single Flow Tasks run overlapped a build. Its median exceeding the five-step median does not imply that adding steps makes a task faster.

**Input-only rerun.** A27 made two explicit presses per trial using the current release helper. All 200 presses across 100 trials were acknowledged in order. The median and p95 from approval through the final delivery report were 16.89 and 23.89 ms. These carry zero verified-completion credit.

### Fresh comparison with a scripted planner

Both transports completed 10 of 10 matched pairs correctly. The old runner made four calls and requested three action approvals. Plan mode requested one sharing decision, one plan and one execution approval. The responses were scripted, so no inference quality or real provider latency is measured.

| Transport | Calls | Median submission to result, ms | p95 submission to result, ms |
|---|---|---|---|
| Loopback HTTP | 4 → 1 | 1,062.81 → 33.18 | 1,080.45 → 34.05 |
| CLI fixture | 4 → 1 | 1,135.50 → 91.61 | 1,433.62 → 316.91 |

**Fault injection.** On both transports, suppressing the first counter change while advancing an unrelated clock produced two false successes out of two baseline trials. The old runner dispatched all three presses. Plan mode stopped after the first attempt both times, with zero false successes. With a lost acknowledgement after the effect, both versions stopped after one attempt on both transports. Each fault had one trial per transport and version. Do not infer a population error rate from these examples.

### Earlier interleaved comparison with fixed input counts

Each cell below covers 100 correct trials out of 100. No trace contained a wrong destination, extra press or missing effect. Times are approval through checked completion. The browser peer returns immediate synthetic replies with no page loading, layout or network latency. Vision was permitted in the final column, and the structured controls required no capture. The comparison used the press-based working snapshot before the final normalization, input-only and sparse canvas changes. Separate release-helper checks above used the later source.

| Surface | Steps | Baseline median / p95 ms | Plan median / p95 ms | Plan with vision permitted median / p95 ms |
|---|---:|---|---|---|
| Flow Tasks | 1 | 249.198 / 255.598 | 1.003 / 1.641 | 0.981 / 1.401 |
| Flow Tasks | 5 | 1,355.512 / 1,379.120 | 2.217 / 3.593 | 2.231 / 3.205 |
| Browser | 1 | 306.594 / 310.809 | 0.623 / 0.814 | 0.627 / 0.787 |
| Browser | 5 | 1,533.162 / 1,545.987 | 2.562 / 4.800 | 2.644 / 5.108 |

**Original miss.** The five-step browser p95 increased by 6.4% in that sample. The repeated pre-change run during builds was noisier still. For 100 matched pairs the one-step p95 changed from 1.952 to 2.749 ms and the five-step p95 from 5.081 to 5.679 ms. The new dedicated comparison above tests the same approval-to-verification interval. Source changes, sample size and concurrent load all differed. The timing difference alone cannot establish which change caused it.

### Local recognition

[On-device recognition](../tests/plan_recognition.rs) matched all six synthetic label crops at 1× and 2×. There were no incorrect labels, abstentions or lookups over 150 ms in this sample. Five outline, duplicate, filled, elliptical and broken icon cases returned the expected candidate counts. OCR took 95.76 ms cold, 23.23 ms warm median and 29.49 ms warm maximum. An earlier cold run took about 191 ms. The test gives the recognizer longer to measure it. Actual dispatch still rejects expired evidence. These measurements exclude capture, the final hit test and verification.

For both the label and icon cases the synthetic clock combined 125, 149, 150 and 151 ms lookup durations with 75, 99, 100 and 101 ms final frame ages. All 18 combinations inside both limits dispatched exactly once. The other 14 dispatched nothing. The browser tests also check the boundary immediately before sending a command and in the page guard.

## Integrated checks

**27 of 27 fixture groups passed.** The runner found 144 distinct tagged Rust checks and ran 27 JavaScript guard checks. Six additional checks exercise the benchmark gate, including the strict 5% boundary, rejection of a changed command trace and rejection of even one wrong outcome. Tagged checks overlap the full-suite totals.

| Development check | Result |
|---|---|
| Rust with plans | 333 passed, 16 ignored |
| Rust default | 182 passed, 16 ignored |
| Formatting and Clippy with warnings denied | Passed in both configurations |
| Default and internal Swift fixtures | Passed, including mode changes, listening and the Swift–Rust bridge |
| Staged engine | 372 passed, 9 ignored in each configuration |
| Signed app and identity continuity after rebuild | Personal build passed before replacement. All six components checked again after installation |

The clean source export verified the pinned engine and contained all 165 WAV fixtures. Both Rust suites passed with takeover enabled. Earlier attempts stopped on manual input, a shared build directory being used by different helper configurations, or a bitmap inspection exceeding its time limit under compilation load. The bitmap fixture passed 16 consecutive attempts under lighter load. The inspection deadline remained unchanged. Only the earlier live planner comparisons used Codex.

## Acceptance coverage

On three held-out five-action sequences, both the structured and sparse fixtures verified 3/3 sequences and logged the expected 15 inputs in order, with one review per sequence and zero planner calls. Recognition in these session cases is simulated.

The [paired transcripts](../tests/fixtures/plan-pairs.jsonl) replay six cases with structured controls and six with sparse controls. Each set verifies one settings read, three stops before input (denial, stale reply and changed identity) and two failures after the first attempted selection. The [session fixtures](../src/computer/plan/acceptance.rs) use a controlled clock and an independent input log. The [transport tests](../tests/interrupt_transport.rs) exercise A22 over private sockets. Additional checks cover the [desktop protocol](../tests/plan_protocol.rs), [switch and Undo exchange](../tests/plan_focus.rs), [native adapter](../src/computer/native/planned/tests.rs), [browser adapter](../src/computer/browser/planned/tests.rs), [JavaScript guards](../src/computer/browser/planned/guard.test.js), [Swift state](../desktop/tests/TaskPlanTests.swift) and [Swift to Rust exchange](../desktop/tests/PlanBridgeTests.swift).

A row records what was exercised. A successful refusal earns no credit as a completed task. Passing a group does not establish every intervention on every platform. The exact [requirements](computer-use-acceptance.md) still apply.

| Gate | Passing isolated evidence | Remaining boundary |
|---|---|---|
| A1 | Complete local commands, ordered counters, unavailable planner and partial command rejection | Counted button fixture has a typed parent |
| A2 | One structured proposal, malformed suffixes, future controls, omitted targets, unsupported suffix before input | Scripted replies only |
| A3 | Plan default, stored individual review, second denial and mode change after a confirmed action | One personal upgrade, no settings migration across machines |
| A4 | Scoped switch read, exact old and new values, denial, one write and separately recorded satisfied state | Native state supplied by fixture |
| A5 | Consequence-based confirmation, changed destination, switch opt-in, verified window and standalone Undo receipt | Simulated AX events and browser responses |
| A6 | Beyond 120 controls, changed row, identity, order, role and canonical label ambiguity | Ambiguous windows stop |
| A7 | Empty canvas, tool, transform and object geometry | Centered 80-point square only |
| A8 | Delayed evidence, unrelated clock, late match, lost acknowledgement and no replay | No real renderer |
| A9 | One repaired suffix with review, replay, repeated surprise and late repair blocked | No repair disclosure after scope or observer loss |
| A10 | Replay, expiry, version mismatch, repeated pause and in-flight browser reply retirement | Physical intervention untested |
| A11 | Marker exclusions, denied disclosure, sanitized history, unchanged synthetic PNG when private content changes and no image on repair | Scripted planner only |
| A12 | Speech onset, spoken approval rejection, correction, pause, resume and Stop | Injected events only |
| A13 | Missing read, wrong role or ancestor, substituted selection, proposed edit and ambiguous goal clarification | Free-form interpretation depends on the selected model |
| A14 | Scoped destination, redirect, public text and document replacement | Scripted browser pipe |
| A15 | Structured controls bypass recognition and produce identical browser method traces and review rows | No real rendering or page-load timing |
| A16 | Denied, truncated, protected, hidden and covered surfaces withhold capture | OS permission changes simulated |
| A17 | Sparse navigation, switch read, five actions and three held-out sets of labels and control positions | Synthetic recognition and separate real crop tests |
| A18 | Ambiguous labels, absent capability, mixed switch and conflicting roles stop input | Limited control patterns |
| A19 | Independent lookup and frame-age boundaries, delayed write, origin offsets, scaling, crop and identity changes | No physical multi-display trial |
| A20 | Full native and browser pixel checks at 1× and 2×, missing tool, open outline, extra marks and missing permission | One fully visible empty surface and a verified operation. The browser bitmap also requires a pinned page editor |
| A21 | Numbered local choice, separate approval, toolbar icon, stale selection, late and lost replies | Rectangle outline in a selection-only toolbar |
| A22 | Blocked writer, key or mouse release, parent EOF, Stop, correction, cleanup timeout and forced exit | Fake input sink, genuine private transport |
| A23 | Replacement, transient scope change, broken observation, lifecycle and same-turn guard checks | No real window server or browser dispatch |
| A24 | Identical-looking controls with hidden consequences get no input | Independent operation required |
| A25 | Full inventory or full canvas comparison, extra marks and loss of coverage | No arbitrary browser canvas input |
| A26 | Isolated draft, exact POST review, receipt and network correlation, early submission, denial, changed destination and duplicate prevention | Opaque edits blocked. No actual network submission |
| A27 | Two independent acknowledgements, no verified result, suppressed counter stops before second press | Explicit independent presses only |

## Rollout

S1 measures ready fixtures. The live measurements above use new processes and disposable windows. S2 still needs practiced participants, ten pairs per person and explicit opt-in. S3 still needs a larger paired sparse sample and the same human comparison. Keep grouped execution internal and vision off by default. No speed claim against a person is supported.

## Earlier live retest review

The two reviews used the merge base at `d120cfd`, untracked implementation files, the user requirements and ADR 0001. The live results exclude pilot versions that relied on a mouse hit through a covering layer or wrote directly to an SVG.

### Standards

The most consequential finding was reuse of approval for a destination the person had never reviewed. Approval now requires an exact reviewed address followed by a matching live link. Sensitive visual links are ineligible. Pausing before planner disclosure preserves a verified navigation without replay. Planner validation checks each requested read even with mixed routing and questions. A follow-up found that reusing an old frame could hide a changed setting. The integrated native read now returns a fresh frame, validates numeric state and checks the full Accessibility tree across capture. The repeated centered-square checks remain at separate trust boundaries in the executor and adapters.

### Spec

Mouse routing could succeed while a layer hid the drawing surface. The controller now independently checks visibility, focus, window routing and the AX hit. An opaque bitmap with an unknown handler receives no draw gesture. The compatible editor owns the shape and Flow verifies its complete inventory after the guarded drag. The drawing request binds by capability and rejects an ambiguous, replaced or transformed surface. The live test keeps that positive control separate from the original blocked case. Local recognition startup uses synthetic pixels, then fresh evidence under the ordinary deadline.

The initial review recorded five standards findings and one judgment call, led by unreviewed destinations, and seven specification findings, led by covered surfaces.

## Earlier isolated review

The reviewers checked the merge-base diff against `d120cfd` and the untracked files. The findings below include the fixes and the evidence that exercises them.

### Standards

| Finding | Disposition |
|---|---|
| A link could be partially covered while its center was still visible. | [The clip guard](../src/computer/browser/clip.js) rejects overlapping boxes and text, unsafe styles and transient changes before using the clip. The JavaScript fixtures exercise an overlay that leaves the center and corners available. |
| Browser frame age was checked before request construction only. | [The adapter](../src/computer/browser/planned.rs) checks again before the pipe write. [The isolated-world guard](../src/computer/browser/guard.js) checks the capture timestamp immediately before navigation. The tests include a delayed write and the 100 and 101 ms boundaries. |
| The review promised only a value check for a submission. | [The compiler](../src/computer/plan/compiler.rs) assigns the confirmation predicate. The browser checks role and predicate together. The review now activates the [persistence warning](../desktop/PlanReviewView.swift). |
| Possible primitive obsession in operation and proof fields. | The proposal decoder is typed and browser command support checks legal pairs. Internal step and proof names still use strings. This remains a maintenance concern. |
| Possible duplication of percentile code. | All four comparison scripts use the same [unrounded median and p95 calculation](../scripts/plan-benchmark.py). |

### Spec

| Finding | Disposition |
|---|---|
| Approval could extend to a new unrelated control. | A newly resolved input needs a matching verified panel transition or a fresh review. A denial following an unrelated counter change leaves the second button untouched. |
| An overlay could supply an unrelated label. | Clip-wide checks reject partial and transient coverage. |
| An interrupted browser read could leave a stale response. | [The pipe](../src/computer/browser/pipe.rs) accounts for a delayed response before reuse. Wrong sessions and lost documents block resume. |
| Total lookup time was treated as frame age. | The executor enforces the 150 ms lookup limit. The adapter checks the final frame at dispatch. [The clock matrix](../src/computer/plan/acceptance.rs) varies acquisition delay and age independently for labels and icons. |
| Submission review did not surface the confirmation warning. | The submission predicate and review-row check now require confirmation. Drafts keep exact value readback. |
| A planner could omit or substitute an explicitly named parent. | Reads and edits match the requested normalized ancestor. Scoped read, wrong-parent and missing-parent cases are covered. |
| A choice could report a stale read. | The session reobserves after a choice and checks the original object and scope. Updated state is read from the new observation. A moved or replaced target stops. |

**Review counts** — Standards identified three contract issues and two maintenance suggestions. Spec identified seven behavioral issues. The reviews overlap on coverage and submission proof.
