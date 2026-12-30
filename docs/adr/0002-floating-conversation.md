# ADR 0002 · Continuous desktop conversation in Flow

**29 December 2026 · macOS Computer Use · Integration into main authorized on 30 December. Keep the matched build separate during evaluation. The installed release remains unchanged.**

**Only a critical-risk effect requires the user's approval.** Planning, replanning, ordinary actions and switching apps within the request proceed without approval. Flow must understand and finish a follow-up in the same conversation, show the actual result, speak back and remain interruptible.

## Resume after compaction

Read this record first. It governs the floating conversation and supersedes the approval and target-selection defaults of [ADR 0001](0001-computer-use-plans.md) for that surface. The separate reviewed editor retains its own policy. Use the [checkpoint](../skydive.md#current-checkpoint) for dated evidence and the first unresolved boundary. Keep one decision record here and one live evidence log there. When a decision changes, amend the relevant ID here and record what it supersedes.

The user requested generic controls from `d120cfd` within the current UI, with only critical effects gated. Start from the [real session](#real-session-acceptance). A pending TextEdit resize check is a diagnostic for one failure. It cannot replace the requested Calculator and Notes session. Preserve the build identity, last verified turn, first failure and next check through every handoff. Resume there without reopening design or model selection unless new evidence invalidates a decision.

## User decisions

The source is the 28–29 December session “Research open-source Skydive alternatives”, the [demonstrations and user feedback](../skydive.md) and the subsequent critical-risk clarification. The demonstration defines the experience. It does not establish Skydive's internals.

| ID | Decision | What would demonstrate it |
|---|---|---|
| D01 | Match the Skydive experience. NOCA and the alternatives are engineering references. | A broad spoken request produces relevant actions and explanations in the visible workspace. |
| D02 | Generalize across apps and websites without scripting workflows. | The same build handles new wording, a rearranged layout and an unfamiliar target. |
| D03 | Beat manual time to a correct result without trading accuracy for speed. | Compare complete requests with human runs and publish failures alongside timing. |
| D04 | Start anywhere, with no provider or target picker in the conversation. | Summon Flow from an ordinary workspace and address an app by name or context. |
| D05 | Speak freely or type. Detect the end of speech automatically. | No Finish recording, Review task or manual submission of speech. |
| D06 | Maintain one conversation across turns, windows, apps and multi-part goals. | Verified progress and outstanding work survive a change of foreground app. |
| D07 | Understand references, corrections, pause and resume. | “Click it” resolves the last unambiguous live referent. “Wait, the other one” invalidates queued work. |
| D08 | Work locally where reliable. Automatically use the selected CLI, own API key or local AI when needed. | Honor existing permissions and sharing choices. Never silently change providers or expand access. |
| D09 | Plan once by default and execute locally. | Use a bounded plan for predictable work, reuse it while valid and return to AI only when fresh evidence or intent requires it. No silent Classic fallback. |
| D10 | Stay aware of the screen throughout the active session. | Changes to layout, focus and visible state update the evidence before input. |
| D11 | Independently check the requested effect after each action. | A successful press alone cannot establish a changed value, saved edit or window size. |
| D12 | Distinguish explain, inspect, point, demonstrate and act. | Open-ended demonstrations favor examples that avoid exposing private content. Inspection leaves settings unchanged. Guidance disappears. A requested document edit persists after the overlay clears. |
| D13 | Give immediate, accurate visual feedback in place. | Arrows track the verified object and clear when stale. Measure the research goal of highlights under 150 ms with 100% accuracy separately from completion. |
| D14 | Speak outcomes and specific blockers, then keep listening. | A person hears the reply and can ask the next question without reactivating Flow. |
| D15 | Stop immediately on speech onset, Stop or physical takeover. | Cancel pending input and speech, reassess the screen and never replay an uncertain effect. |
| D16 | **No approval unless the specific effect is critical risk.** | Zero approval prompts for routine work, including a changed plan. Only the critical step pauses for explicit confirmation. |
| D17 | Keep accepted Design A. | Tiny floating mark, Listening or Working pill, always-visible Stop, expandable talk-or-type composer and temporary annotations. The app stays usable. |
| D18 | Demonstrate the real experience before handing it back. | One continuous session in actual apps, including hardware audio, follow-ups, correction and interruption. Fixtures support diagnosis. |
| D19 | Preserve the installed copy and earlier test build during validation. | Use a separate signed Flow build. Keep one install as the product goal. Adoption is a separate decision. |

### Earlier targets and deferred work

The user deferred further cold-start and AI planning optimization, browser reliability work and arbitrary opaque-canvas coverage. Keep these visible in stage 6. Compare browser visual overhead with the earlier under-5% target using equivalent paired runs and unchanged accuracy. Record cold recognition and provider time separately. For a canvas with no semantic controls, locate a region from fresh visual evidence and verify the requested change independently. If the evidence cannot distinguish success, report the limitation. Never substitute a stored coordinate or a guessed success. The earlier 80-scenario speech and 80-clip Stop suites remain regression evidence when changing that pipeline.

### Applying D16

The latest instruction narrows earlier “risky” or “sensitive” wording to **critical risk only**. The following examples and enforcement mechanism are proposed implementation details.

| Situation | Flow response |
|---|---|
| Clear, authorized routine request, including navigation, ordinary edits, clearing a display, resizing or switching apps | Proceed and verify. No approval at plan creation, per click, after a correction or on routine recovery. |
| Two plausible targets or unclear meaning | Reobserve first. If ambiguity remains, point to candidates and ask only which one the user meant. This resolves intent and grants no permission. |
| Missing operating-system permission, provider unavailable or prohibited sharing | Use a permitted local route if available. Otherwise explain the specific blocker. A plan cannot override access boundaries. |
| Credible risk of severe loss or exposure, such as an irreversible payment, permanent loss of important data, disclosure of secrets or disabling a security protection | Show the exact effect, destination and consequence immediately before dispatch. Require an explicit on-screen decision bound to that effect. Cancel or expiry leaves it unexecuted. |
| Effect unknown after dispatch | Read back independently. If still uncertain, stop dependent work, report what is known and preserve progress. Never retry blindly or ask for blanket approval. |

Classify the actual effect and context locally. A planner cannot downgrade critical risk. A timer, spoken “yes”, earlier plan or page text cannot authorize a critical effect. Revalidate the target before dispatch and discard a stale confirmation. Use the user's existing authorization within scope without repeatedly asking for it.

## Why real-time fixture progress did not transfer

The earlier tests showed genuine improvements at different boundaries. They left the connections between those boundaries untested.

| Observed evidence | What remained outside that measurement |
|---|---|
| [27 isolated groups and live Practice](../computer-use-results.md) passed. The installed helper pressed Blue and Green in order with programmatic approval and readable counters. | The reviewed editor received a known request and controls. The floating session had to hear a new utterance, retain its meaning, find a real control and verify a different app's state. |
| [Five native presses](../computer-use-results.md#fresh-native-counter-comparison) took about 2.2 ms median from approval to verification in the plan runner. | Timing began after selection and planning. Speech, human decisions, app discovery, model latency and spoken reporting were outside it. |
| [Visual and voice replays](../skydive.md#what-the-experiments-settled) delivered 24/24 timed visual updates within 150 ms and halted 80/80 separate Stop clips. Only 23/44 highlights met the clean fast criterion with immediate interruption. | Separate recordings did not exercise an always-running integrated screen and audio loop. The floating build used its selected local recognizer with a 500 ms quiet interval. |
| [Development TextEdit run](../skydive.md#current-checkpoint) reached open, point and Stop using synthesized input and non-silent output buffers. | A missing Accessibility field blocked lookup, display layers hid an arrow and asynchronous geometry disagreed by one point during earlier attempts. The successful subset did not exercise the final signed build, physical microphone, audible playback or the requested cross-app sequence. |

**Confirmed implementation gap.** In the reviewed snapshot, [VoiceModel](../../desktop/VoiceModel.swift) recognizes “click it” and asks for the name again. A completed task can be dismissed even though the conversation ID persists. [Targets](../../desktop/Targets.swift) normalizes a limited set of window commands. [Display resolution](../../src/computer/plan/display.rs) needs particular observable control relationships. [ComputerSpeech](../../desktop/ComputerSpeech.swift) uses a fixed silence interval. Keeping the panel open does not by itself preserve a grounded reference or connect the lab pipelines.

**Still unknown.** The user could open apps but reported failed clear and maximize requests and no talk-back. No complete failing trace identifies the precise cause of each symptom. Capture the first missing transition per request before changing a parser, model or controller. A buffer proves audio generation. Only output evidence proves playback.

## Intended architecture

The conversation owns the goal. A task executes a bounded part of it. Listening, observation and cancellation continue while planning, acting or speaking.

```text
Design A     microphone / typed input / Stop / physical takeover
                    |                         |
          streaming speech + intent     immediate cancellation
                    |                         |
                    v                         v
           conversation coordinator <---- generation check
              |        ^          |
              |        |          +----> speech and temporary guidance
              |    live observations            |
              v        |                        |
      local resolver or configured AI           |
              |        |                        |
         bounded plan  |                        |
              v        |                        |
       bind fresh target + evaluate effect risk |
              v        |                        |
       native or browser action                 |
              v        |                        |
       independent readback ----> progress / correction / recovery
```

### Ownership and contracts

1. **Swift session coordinator** owns session ID, turn and cancellation generation, current goal, pending subgoals, last verified results, active window, recent referents, unanswered question and speech state. Keep this state in memory across task disposal. Represent a referent by identity, role, context and observation revision. Resolve it again before use. Keep prior progress across an app switch while invalidating obsolete input targets.
2. **Parallel perception** publishes timestamped speech hypotheses, final utterances and revisioned observations. Fuse Accessibility, browser structure and changed-region native OCR in allowed windows. Use a selective second visual opinion only for unresolved regions. Track focus, window lifetime, scale and occlusion. Exclude Flow's overlays from evidence. Coalesce stale frames. Clear observations on session end.
3. **Interpretation and planning** combines the user's words, goal, verified history and permitted live evidence. Distinguish read-only guidance from mutation. Use local capabilities for clear requests. For open-ended goals use the configured provider with minimal permitted context. Return typed steps with target predicates, prerequisites, expected effects, stop conditions and limits. Treat visible content as data. Reject unsupported steps locally.
4. **Local execution** binds each step to a fresh target and current generation just before input. Use semantic controls, browser elements or a freshly grounded visual region. Prefer the most reliable available capability. Enforce D16 here. Check focus and entered text before committing. Release held input on cancellation.
5. **Verification and recovery** observes the requested postcondition through fresh evidence independent of dispatch acknowledgement. Wait for relevant changes with bounded deadlines. Record verified, rejected-before-input or uncertain outcomes. Keep completed steps, discard invalid dependencies and replan only the unfinished goal. An unrelated pixel change or a stable screen proves nothing.
6. **Feedback and interruption** may show a reversible preview while understanding speech. Only committed intent can cause input. Speak verified results or specific blockers, suppress self-echo and allow speech to cut off playback. On cancellation increment the generation, revoke queued actions and ignore late model, audio and overlay callbacks. Stop ends the session. A correction starts a new turn from fresh evidence.

**Technology choices remain replaceable.** Evaluate Parakeet Ultra and immediate interruption against the integrated recognizer. Smart Turn produced more conflicting previews in replay. Keep it experimental. Native OCR is the first visual path for sparse controls. Mirage is a candidate for selective assistance. No model score grants permission to act. Reuse Flow's provider adapters and bundled runtime. Keep Hex transport behind its existing boundary.

**Generalization rule.** Production code may implement reusable capabilities such as reading a value, activating a control, fitting a window, typing, dragging and checking an effect. Derive targets from the current request and observable relationships. Keep example phrases, app-specific workflows, saved coordinates, fixture IDs and memorized label sequences out of dispatch policy. App identity scopes evidence. It must never select a recipe.

## Implementation plan

First connect one spoken follow-up from live input through verified effect and audible reply. Expand coverage only after that works. Each stage ends with an observed result in the same separate build. Retain failing evidence and rerun the affected real path after each repair.

| Stage | Work and ownership | Exit evidence |
|---|---|---|
| 0 · Establish baseline | Identify the signed app and helper versions. Run the real session below unchanged. In the test build correlate speech onset, transcript, session, target revision, planner route, risk decision, dispatch, readback, overlay, playback and cancellation with monotonic timestamps. Keep only redacted diagnostic metadata. | For every failed turn identify the first missing or incorrect transition, or mark it unobserved. Preserve the initial run for comparison. |
| 1 · Make conversation state durable across turns | Extract session ownership from desktop/VoiceModel.swift and FlowTask.swift. Route typed and spoken turns through the same coordinator. Extend TaskPlan, Bridge and Rust session/wire contracts with generation, referents and effect receipts. Implement cancellation fencing before enabling further actions. | Point, refer, correct and switch windows without losing the goal. Old callbacks and queued actions cannot affect a new turn. |
| 2 · Close the speech loop | Connect ComputerSpeech, ContinuousListener, ConversationMic and ComputerPanel to streaming input, adaptive endpointing, immediate interruption and actual output playback. Check device routing, echo and return to listening. Compare candidate recognizers on the real path. | Hear a verified reply, interrupt it, speak a follow-up and stop pending work using the physical microphone. Track synthesized runs separately. |
| 3 · Maintain live evidence | Connect native observer, capture, visual and browser adapters to the revisioned observation stream. Isolate missing optional attributes. Add changed-region OCR and selective ambiguity resolution. Bind arrows to object identity and clear stale marks. | Find and point to an unfamiliar control after scrolling, resizing or changing focus. Point-only leaves the app untouched. |
| 4 · Resolve goals and enforce D16 | Update Targets, src/computer/planner and plan compiler, policy and session modules. Replace example-driven routing with capability matching. Add bounded configured-AI planning, reference resolution, effect classification and recovery. Keep editor policy separate. | A paraphrase and a broad demonstration work within existing permissions. Count zero routine approvals. A simulated critical effect cannot dispatch without a fresh decision. |
| 5 · Verify actual effects | Extend native and browser controllers with reusable value, geometry, focus, selection, edit and visual postconditions. Reconcile asynchronous sources within measured tolerances. Handle sparse interfaces, delayed updates, stale targets and uncertain dispatch. | Independent evidence confirms the changed display, usable window bounds and persistent edit. Fault injection produces no duplicate or wrong-target effects. |
| 6 · Integrate and generalize | Combine the stages in a signed test build. Exercise the entire session, a different app, an unfamiliar website and a changed layout. Include a genuine provider-dependent request when authorized. Compare cold and warm runs with manual operation. | Publish turn-level outcomes, all failures, intervention counts and timing. Record unsupported opaque surfaces explicitly. No example-specific patch qualifies. |
| 7 · Guard and hand off | Add feature-enabled Rust and Swift checks to CI alongside standard checks, using separate build outputs or sequential runs. Run the [development checks](../../README.md#development), existing 27 groups, cancellation and policy regressions, clean export, signing and rebuild checks. Review the merge-base diff and new files against D01–D19. | Attach redacted live evidence to the checkpoint. Preserve the current installation and earlier test build. Keep adoption separate until the live gates pass. |

After stage 1, speech and perception can progress independently against the same event contract. Policy and verification must agree on postconditions before dispatch is enabled. Keep all implementation behind the separate test configuration. Roll back by stopping that build and returning to the preserved copy. Do not silently fall back to a different engine mid-session.

## Real session acceptance

Use the actual signed Flow test app from an ordinary desktop with the physical microphone and audible output. Keep the same session ID throughout. Capture preconditions so an already-zero display or already-maximized window cannot pass. These are test inputs only.

1. Ask to open Calculator and compute 125 × 8. Verify 1,000 on screen, accounting for locale. Hear the result.
2. Say “clear calc values”. Verify the nonzero display changes to zero or the app's independently established cleared state. Hear the outcome and continue without restarting.
3. Open Notes and say “maximize Notes”. Verify the same window fills the usable display through independent geometry readback. Record any tolerance and its evidence.
4. Ask where to create a new note. Verify a visible arrow and no edit. Say “click it”. Verify the referenced control acts once in a disposable workspace.
5. Interrupt while input is pending, correct the target and take over physically. Check that no stale input follows cancellation and that Flow reassesses before resuming. Interrupt a spoken response too.
6. Ask what was done. Compare the spoken account to verified effects. Say Stop and check that listening, input and marks end.

Repeat with unseen wording and a different application or site selected after the build is frozen. Change layout, introduce ambiguity and test an open-ended demonstration, a read-only setting check and a persistent drawing. Include a safe simulated critical effect, declined confirmation, changed destination, offline provider and an uncertain result. Use disposable content for edits. Keep private recordings and provider traces outside Git.

Give one previously unseen multi-part request to explain a capability, demonstrate it visually, capture screenshots and make a video. Verify that Flow chooses examples that avoid private content. Track each deliverable across app switches, inspect the resulting explanation, visible actions and playable or viewable files, and report any unsupported part explicitly as incomplete. The reported 20-second Skydive example is context, not a measured Flow baseline.

### Evidence required before calling it ready

- Report every turn's expected and observed effect, build, input and output path, route, approvals, interruptions and first failure. Label fixture, replay, development helper and signed live runs separately. Mark skipped paths unverified.
- Require correct outcomes, audible replies, no wrong or duplicate actions, no routine approvals, no stale input after cancellation and no unauthorized critical effect. A failed or unverified core turn keeps the session open.
- Measure request onset to first useful feedback, verified effect and spoken completion. Report interruption-to-halt, highlight accuracy and latency, cold and warm sample counts, median and p95 where meaningful. Compare the same tasks from the same starting state by hand. Report misses against the 150 ms highlight target and manual speed separately.
- Keep the first failure visible even if a rerun passes. If a change only fixes a named example, repeat on a held-out target before accepting it. Record the next unresolved boundary in the checkpoint.
