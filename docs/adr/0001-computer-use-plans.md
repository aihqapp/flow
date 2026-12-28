# Approve a Computer Use plan once and verify each step locally

**Proposed · 28 December 2026 · Flow Voice for macOS**

People want to say “Open Settings, go to Notifications and check Banner alerts” without supervising each click. Flow should interpret exact commands locally, request one bounded plan for other predictable tasks and execute it with local checks. The user reviews routine work once and stays in control of sensitive actions and changes to the plan.

[Implementation plan](../computer-use-implementation.md) · [Local visual grounding](#local-visual-grounding) · [Acceptance tests](../computer-use-acceptance.md) · [Vocabulary](../../GLOSSARY.md) · [Current behavior](../computer-use.md)

## Why change

The current model path requests a step at a time. Three clicks took four planner requests including the final report. The [isolated measurements](../computer-use-implementation.md#baseline) show where turns and repeated approvals add time. They do not establish an advantage over a human.

Removing prompts also removes a chance for someone to catch mistakes. In a [fixture trial](../computer-use-research.md#what-i-reproduced), an unrelated field change allowed a second proposal for the same press. Another trial showed a positive planner report after an unverified effect. Before grouping approvals, Flow needs reliable evidence for each effect and a way to prevent a second dispatch when the first may have landed.

## Product requirements

- Optimize time to a **correct result**, including the person's review time. Test simple pointing, drawing and checking a setting separately. An unsafe, wrong or duplicated effect fails the test regardless of speed.
- Work from capabilities exposed by the selected target. A new app with familiar controls should work without a new workflow, saved coordinates or an app-name lookup table.
- Default to **Approve plan**. Offer **Approve each action** as an optional toggle. Ask again for a sensitive action or when unexpected conditions require a new decision. There is no standing permission between tasks.

## Proposed decision

1. **Use the shortest route with enough evidence.** Compile a complete exact command locally, even when a planner is configured. For a less literal goal, request one structured plan from the selected planner with explicit sharing consent. Offline stays offline. Count a planner request at the Flow interface. Provider internals and speech recognition are separate costs.
2. **Put one executor in Rust.** Flow Tasks, Buttons and Browser use the same validation, approval, interruption and result rules. Swift presents the actual plan and relays a decision. A model can propose actions and expected results. Only local code may resolve targets, decide risk, authorize dispatch and verify effects.
3. **Resolve controls as they appear.** Review the intended control, value and effect up front. Bind a unique live control immediately before use within a pinned window or browser document. Prefer Accessibility or the DOM. Use scoped local visual evidence only where it can establish the required facts. A new reference for the same verified target is ordinary. A different target or changed consequence requires review.
4. **Grant only the reviewed work.** Bind approval to this session, revision, ordered steps, target scope and limits. Require a fresh decision at a sensitive effect. Hand protected interactions to the person. Keep the existing explicit opt-in for app switching. Stop, manual takeover and voice corrections invalidate pending authority.
5. **Check the requested outcome locally.** Show exactly what Flow will verify alongside the original goal. Require evidence for each promised outcome. Observe immediately and wait only while a specific condition is pending. Never repeat uncertain input. When a known-safe step cannot start, resolve it locally or ask the planner once for the remaining work within the existing disclosure. Present the change before resuming. There is no final model call to declare success.

## Local visual grounding

Some apps expose a single canvas to macOS Accessibility (AX) or the browser DOM while drawing their own controls inside it. **Let Flow locate and verify routine controls inside that surface on the device.** Include this path in the same implementation as plan approval. A control can be missing from a complete inspection. A denied, truncated, protected or contradictory inspection must stop.

| Available evidence | What Flow does |
|---|---|
| AX or DOM provides the target and outcome | Use it directly. Zero visual captures, recognition work or extra planner requests. |
| A trusted container is visible but its children or state are missing | With **Use local vision** enabled for this task, inspect the smallest authorized region. Match text or a reviewed icon against control geometry, context and a live hit test. Show the intended action and how it will be checked in the plan. |
| Multiple matches, unknown effect, a sensitive action supported only by pixels, or no reliable check | Ask for a local choice where it can resolve ambiguity. Otherwise hand control to the person. Never guess or send a screenshot to resolve the failure. |

For example, a settings view may expose one pane with no accessible children. Flow can select a uniquely labeled tab in a visible tab strip, verify the selected tab and new heading, then read **Banner alerts · Off** from the matching row. That takes one routine approval. A changed highlight alone cannot prove the switch state. A visual-only read grants no permission to change it.

Take the idea of [searching a changed region first](https://github.com/EschatiaLabs/localdive/blob/06b0ed26c30a3169b5edf0b869c93b0cec32cb4a/src/localdive/grounding/grounder.py#L95-L131) and [measuring target hits and latency](https://github.com/EschatiaLabs/localdive/blob/06b0ed26c30a3169b5edf0b869c93b0cec32cb4a/docs/grounding-benchmark.md) from localdive. Keep the search inside the approved surface. Recheck after review and immediately before input. Verify the requested effect from a fresh observation. Conflicting evidence or a missing acknowledgement stops the run without replay.

The [execution contract](../computer-use-implementation.md#local-visual-grounding) defines the capture, matching and verification rules. [A15–A21](../computer-use-acceptance.md#local-visual-grounding) and [S3](../computer-use-acceptance.md#proposed-speed-gates) require paired structured and sparse fixtures, correct completion, and separate timing against the same human and runner targets. Keep a failing visual capability disabled independently of the structured path.

## Considered options

| Option | Trade-off |
|---|---|
| Keep the current planner loop and approve each click | A fresh model view helps with surprises. Predictable navigation pays for every round trip and prompt. Keep individual review available independently of planning frequency. |
| Record macros or add a fast path per named app | Fast on a memorized layout. The wrong row or document can occupy the same position later. Reuse typed operations and live control identity instead. |
| Run a vision-language model on every screenshot | Adds inference, image handling and startup cost to routine work. Limit perception to missing evidence, use local recognition first and refuse uncorroborated coordinates. |
| Approve a goal and let a model or script run freely | Minimizes interruptions but leaves later effects, scope and retries outside the user's review. |
| Adopt a second agent runtime | [BUADive and the other projects](../computer-use-research.md#buadive-deserves-a-closer-look) provide useful examples of local waits and steering. Flow already has an isolated planner, native controller and browser. Keep one installation and one authority for input. |

## Consequences

The executor gains responsibility for evidence, identity and cancellation across several steps. An opaque canvas, ambiguous “that”, unknown button effect or unobservable setting can still require a choice or manual work. A single click may remain quicker by hand. Measure that outcome honestly and leave the user's pointer available for takeover.

Build the shared policy, all three desktop paths, the toggle and the tests together. Require [matched human timing](../computer-use-acceptance.md#proposed-speed-gates) before making a route the default. Keep CLI simulation, standalone Undo and Redo, watches, Ask, Dictation and the pinned engine independent. This proposal supersedes the earlier research recommendation to retain a prompt for every press and prioritize guidance. The [current release contract](../computer-use.md#current-contract) remains in force until implementation and verification.
