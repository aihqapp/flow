# Implementing Computer Use plans

**Implementation contract** · [Fixture results and limitations](computer-use-results.md) · [ADR 0001](adr/0001-computer-use-plans.md) · [Acceptance tests](computer-use-acceptance.md) · [Current contract](computer-use.md)

Build one path from a submitted goal to an observable result. The unit of approval is the reviewed plan. The unit of execution is one guarded operation. Deliver the [work packages](#delivery-order) in dependency order in one PR, with no intermediate release. Names, limits and timing targets below are proposed implementation choices.

[User experience](#user-experience) · [Proposal contract](#proposal-contract) · [Evidence](#binding-and-evidence) · [Local visual grounding](#local-visual-grounding) · [Approval policy](#approval-policy) · [Recovery](#execution-and-recovery) · [Release](#integration-and-release)

## Baseline

An isolated run used the release-mode `flow desktop` helper, synthetic windows, a recording controller and scripted loopback replies. The client immediately answered reviews. These are median milliseconds from runner start to result, excluding Swift, human reaction, microphone, actual model inference and real app rendering. Sample sizes are per cell.

| Command | Buttons, 20 runs | Offline, 20 runs | Scripted model, 20 runs | Same script with 250 ms added per call, 5 runs | Model calls today → proposed on a predictable path |
|---|---:|---:|---:|---:|---|
| Click Blue | 138 | 326 | 420 | 900 | 2 → 0 exact, 1 otherwise |
| Click Blue, Green, Blue | 309 | 841 | 998 | 1,941 | 4 → 0 exact, 1 otherwise |

Across all scenarios, 250 of 256 trials produced the scripted outcome and six stopped on takeover. The script supplied the actions. These counts measure orchestration. Recognition accuracy remains unknown. Reproduce with the [fixture technique](computer-use-research.md#what-i-reproduced), recording first dispatch, final result, calls, reviews and exact input trace. Keep cancellations in the denominator.

The [native loop](../src/computer/runtime.rs) and [browser loop](../src/computer/browser.rs) wait 170 ms and 300 ms respectively after an action. [TaskView](../desktop/TaskView.swift) also guards each new approval for at least 450 ms or the system double-click interval, whichever is longer. Remove repeated model turns, redundant prompts and unconditional sleeps. Preserve the accidental-click guard. Report the human cost of the remaining approval.

## User experience

| Submitted intent | Review and execution | Evidence shown |
|---|---|---|
| “Click this” | Anchor the user's explicit point or numbered choice before Flow takes focus. Highlight the unique control in the selected window. Without a stable binding, ask which control. Approve once. | Show the actual state change if observable. For a plain input request, report **Sent to app** after positive acknowledgement. |
| “Open Settings, go to Notifications and check whether Banner alerts is on” | Show two navigation actions and one read. Resolve the tab only after Settings opens. In the expected window, take one approval and no further model turns. | Report **Banner alerts is off** from the live switch. Never toggle for a read. Clarify “check that” if read versus change is unclear. |
| “Turn Banner alerts on” | Read the exact switch first. If already on, return the state without a click. Otherwise review the change at the point of effect. | Require the same switch to read on. Mixed or unknown state prevents a toggle. |
| “Draw a square” | Preview the proposed tool, position and size on the selected canvas. Select the rectangle tool only if needed, then issue one equal-axis drag. | Require a new square in the expected place. An acknowledged mouse-up alone cannot verify a shape. |
| “Fill this out and submit” | Show the fields and proposed values. Only verified draft-only edits can precede the submission review. Confirm any earlier disclosure before it can happen. | Report field readbacks and submission evidence separately. A changed recipient, payload or destination voids the pending review. |

**Approve each action** lives in Computer Use settings and is visible on the review. Default off on new installs and upgrades. Explain the new default inline on first review. Store only this preference per Mac outside sync, history and planner settings. Turning it on requires one decision per dispatch, with the full plan visible from the first decision. No extra plan click. A sensitive dispatch gets one specific review in either mode. An invalid preference selects individual review. Lock the mode at submission. Changing it during a task stops and rebuilds the remaining review.

Submit a typed or edited voice draft explicitly. Submission permits scoped local inspection. Show **Approve plan**, **Edit** and **Cancel** with the selected target, ordered actions, exact values, conditions, expected results, unresolved future selectors and any later confirmation. Highlight sensitive rows. Display one decision at a time. Derive every row from validated operations, escape untrusted text and make long values fully inspectable. Keep progress, **Pause**, **Stop** and Escape available throughout.

A local read with no input or external disclosure needs no action approval. For an actionable plan, combine the first review and **Start task** into one decision after preparation. If the only dispatch is sensitive and its details are resolved, the specific review is sufficient. A separate sharing decision is necessary only when the submission did not already explicitly authorize the required data transfer. Label it **Share for planning**. No start, transcript, choice, answer or model response supplies execution authority.

## Ownership and execution path

Add `src/computer/plan.rs` and private modules under `plan/`. Expose a session that accepts a submitted task and handles observations, decisions, cancellations, planner replies and dispatch receipts. It emits a request for inspection, planning, user review, one dispatch or a terminal result. Drive the same session through real adapters and deterministic fakes with an injected monotonic clock. Keep the decision logic independent of Swift, process I/O and the planner.

| Owner | Responsibility |
|---|---|
| Rust session | Sole owner of the immutable validated plan, scope, step cursor, revision, limits, sharing consent, outstanding prompt, hardware baseline and dispatch ledger. Only this module creates a single-use dispatch permit. |
| Local compiler and selected planner | Produce the same restricted proposal. Neither holds a controller, approval token or access to a dispatch method. |
| Native and browser adapters | Observe, resolve, identify capabilities, recheck and apply one permitted operation. Return typed observations and a dispatch receipt. Keep native, browser and undo identities distinct. |
| Swift | Prepare the task, display Rust's review, collect decisions and steering, show evidence and teardown. Never iterate approval messages on the user's behalf. |

The session moves through `prepare → resolve → review → recheck → dispatch → verify`. A read or satisfied condition can go straight to verification. On verified evidence advance the cursor and resolve the next step locally. Re-enter review only for the reasons below. End on the final local result. No planner “done” request.

For a routine task with multiple steps, the normal path looks like this.

```mermaid
sequenceDiagram
    participant U as Person
    participant F as Flow session
    participant M as Selected planner
    participant T as Pinned target
    U->>F: Submit goal
    F->>T: Inspect locally
    opt Local grammar cannot express the goal and sharing is authorized
        F->>M: Goal and minimized observation
        M-->>F: One typed proposal
    end
    F->>F: Validate steps and required outcomes
    F-->>U: Review actions and success criteria
    U->>F: Approve plan
    loop Each reviewed step
        F->>T: Bind the current target and recheck scope
        F->>T: Perform one guarded operation
        T-->>F: Receipt and local evidence
        F->>F: Verify before advancing
    end
    F-->>U: Report verified outcomes
```

### Routing and sharing

1. Pin the user-selected target. Apply existing privacy, size, controller identity and permission checks before planning. Remember the Computer Use planner on this Mac. Offer the default CLI when a new profile needs AI. Respect explicit AI-off choices. Skip provider initialization and screen capture for an exact command that can use structured controls.
2. Compile the **entire** request using existing Buttons, native and Browser grammars plus typed read, desired state and geometry operations. Separate parsing from lookup so later steps can name controls that have yet to appear. Never execute a partial prefix. A missing point, ambiguous value or duplicate label is a local question. Buttons remains press-only. Offline offers correction for unsupported language.
3. For remaining goals, validate the selected CLI, HTTPS API or loopback configuration and disclosure. Show provider, scope, data categories, whether images are included and the maximum requests. If sharing is declined, stay local or end. No readiness call, provider substitution, install, hidden cloud escalation or fallback to a per-step loop.
4. Build one minimized observation. Prioritize focused, enabled and goal-relevant controls with row and ancestor context before static labels within the native 120-entry planner outline. Mark omissions. Keep the complete local snapshot for binding. Use filled flags instead of editable contents. Exclude protected fields, unrelated editors, selections, raw prior steps, clipboard data, credentials and URL secrets. Include only user-supplied literals needed for the task or local placeholders. Preserve the browser's public-page restrictions.
5. Separate local visual access from planner image sharing. Default both off. Respect Privacy Shield, selected-window restrictions and provider image support. For an independently authorized planner request on a fully inspectable native window, allow at most one disclosed, locally masked image. Never include sparse surfaces, local visual captures, recognized text or derived features. Withhold the image if safe masking or scope cannot be established. Screen content and planner output are untrusted data. A loopback server can forward data too.
6. Request one proposal through [planner.rs](../src/computer/planner.rs) and [planner/local.rs](../src/computer/planner/local.rs) using the same versioned schema. Keep isolation, cancellation and the current 90 s, 512 KiB context, 64 KiB reply and 16 MiB encoded image ceilings. No automatic retries. A question or invalid reply grants nothing. An answer requiring new inference is an explicit revised submission. Count all attempts, including errors.

### Proposal contract

Use strict tagged Rust types with a matching JSON schema. The top level is exactly one of `{version: 1, steps: [...], outcomes: [...]}` or `{version: 1, question: "..."}`. For providers requiring all keys, use required nullable alternatives and enforce exactly one non-null branch in the decoder. Normalize to the same internal type. This decoded example scopes a future control to the panel the previous action must reveal.

```json
{
  "version": 1,
  "steps": [
    {
      "op": "activate",
      "target": {"role": "button", "name": "Settings"},
      "expect": {"kind": "appeared", "target": {"role": "group", "name": "Settings"}}
    },
    {
      "op": "activate",
      "target": {"role": "tab", "name": "Notifications", "within": "Settings"},
      "expect": {"kind": "selected"}
    },
    {
      "op": "read",
      "target": {"role": "switch", "name": "Banner alerts", "within": "Notifications"},
      "expect": {"kind": "state"}
    }
  ],
  "outcomes": [
    {"kind": "report_state", "step": 3}
  ]
}
```

This is fixture data. Production code must also accept different names, languages, containers and layouts. No path is keyed to Settings, a bundle ID, a host or a named app.

**Define success before approval.** Compile a nonempty list of required outcomes alongside the steps. Each outcome references a one-based step and inherits its exact target, arguments and scope. Match `report_state` to a typed read, `value_equals` to a desired value, `visible` to the named destination, `selected` to the chosen item, `counter_delta` to a specific linked counter and `rectangle_at` to the previewed shape. Bind the counter and expected delta before input and verify each increase separately. Reserve `input_count` for explicit independent local event requests. Never downgrade a failed result check to an input count. Reject dangling references, incompatible predicates and uncovered user requests. Preserve these requirements across repair even when step numbers change.

Extract explicit subjects, requested counts, read versus change, desired values and geometry from the original command independently of the proposed steps. Show the goal next to **What Flow will verify**, generated from those bound outcomes. A request to read a switch cannot be fulfilled by selecting a tab. If the local compiler cannot determine whether an outcome covers an ambiguous goal, ask for a clarification or let the person select the intended result before review. Never infer completeness from valid JSON. At completion require a matching receipt for each outcome and recheck final-state predicates after any later steps that could invalidate them. Distinguish “was read” from “is still true”.

- A named selector contains an allowed role, a semantic label (`name`) and optionally a unique named ancestor or row (`within`). Match the label exactly against the accessible name on AX or DOM. Only on an authorized sparse surface may the same label match corroborated local text with the [visual checks](#capture-and-identify-a-control). Normalize whitespace and Unicode consistently without collapsing distinct matches. Bind identifiers and parent identity locally. A numbered reference is usable only in the observation that produced it.
- For an unnamed control the local compiler can bind a `picked` selector to a deliberate choice in the current observation. Keep this variant out of the planner schema. Capture the parent, chosen boundary, role, local appearance and expected change before approval. Highlight the selected object. For “Click this” on an unnamed drawing tool, confirm a unique tool in the approved toolbar and require a new selected state on that exact tool. A moved, ambiguous or expired pick needs a new choice. A model cannot supply a pick, PID, live object handle, arbitrary selector, coordinates or a future reference.
- Keep a flat ordered list. Allow `read`, `wait_for`, `activate`, `set_text`, `set_state`, `select`, `scroll`, `navigate`, `select_tool` and `draw_rectangle` only on adapters advertising that capability. The only implicit branch is “already satisfied” for a declared desired state. No loops, hidden retries, arbitrary predicates, scripts, free-form browser commands, generated shortcuts or shell access. Expand explicit finite counts before review.
- Each operation fixes its argument type and minimum proof locally. Text and option values, destination URLs, tool, dimensions and direction are literals reviewed by the person. Bind values to user input or a separately displayed edit. Never transfer observed private data into another field or origin. Permit navigation only through the existing URL validator with reviewed destinations. Treat unrequested effects as invalid.
- Reject unknown, duplicate or irrelevant fields, unsupported roles or combinations, nonfinite or out-of-range numbers, oversized data, unsafe text and empty plans before any input. Reuse the stricter existing per-surface limits. Enforce at most 32 operations per task, 12 presses for Buttons, five minutes per decision, 30 minutes overall, one initial proposal and at most one repair. Carry spent budgets across revisions. Preserve stricter existing transition and history limits.
- Keep existing explicit local operations such as launch, focus, keyboard, pointer and tab management available behind their current capability checks and the policy below. They get typed internal variants, never a model escape hatch. Commands such as watch, undo, redo and browser follow-up cannot be smuggled inside an approved sequence.

## Binding and evidence

**Native.** Extend [the controller snapshot](../src/bin/control/mod.rs) with parent links, selected state, available actions, typed values and a document key where available. Read AX booleans and numbers in [ax.rs](../src/bin/control/ax.rs) and [cf.rs](../src/bin/control/cf.rs). Distinguish on, off, mixed and unavailable. Keep protected values unread. Preserve the 512-node safety cap and reject truncated or unsafe observations. A short planner outline never authorizes an omitted current control.

Pin the controller identity, app identity, launch time, PID, window ID and document identity. Offer a local chooser for multiple distinct standard windows. Reject ambiguous bounds, sheets, blocked apps, lost permissions and unverifiable document changes. A task without document identity may operate on clearly window-scoped controls. Require stable document evidence for document edits. An app switch needs explicit opt-in and a specific review. Pin the destination before using it. If an approved launch reveals a new window, get a fresh binding and review the remainder. Never adopt the frontmost window silently.

**Browser.** Keep [the disposable profile](../src/computer/browser.rs), top-level controls, isolated world and blocked downloads. Pin tab ID, frame, origin, route, loader and execution context. Bind a DOM object within that document. The first exact public URL from the user can be reviewed in the plan as the initial destination from `about:blank`. Never grant a wildcard origin. After navigation require the reviewed destination, same tab and expected page evidence before binding the new document. An unexpected redirect, new tab or reload invalidates authority before any further input or planner disclosure. A browser follow-up starts a fresh review even if the profile stays open.

**Common rule.** Resolve exactly one visible, eligible match. A future selector must have a preceding verified transition that makes its container available. Pin the first resolved identity. A different snapshot index with that identity is fine. Replacing the object, changing the row, role, value implicated in the decision or destination is material. Never choose by confidence score alone. Before dispatch recheck all conditions with the adapter's freshest snapshot. Keep existing stricter controller and browser checks. A stale check can only trigger another observation if the adapter guarantees no input was attempted.

**Pointing.** Capture “this” only through a deliberate pick in the selected window or a numbered control from the active observation. Convert a point to an AX hit or DOM target locally and highlight it. If the hit identifies only a container, use the [local visual rules](#local-visual-grounding) inside it. A pick supplies location, never permission or the meaning of an unknown control.

**Drawing.** Require known bounds, a stable document and view transform, a verifiable rectangle tool and readable object geometry or permitted local pixels. If size or position is unspecified, offer a centered 80-point square in a clear region as an editable preview. Require a choice if it will not fit. Convert logical points at the current display scale, ensure the whole path is inside the unobscured canvas and recheck the transform before mouse-down. Use a single straight drag with equal x and y deltas. An unknown tool, rotation, active selection that could move, or a canvas without reliable evidence stops before drawing.

**Proof area.** Establish the complete editable surface before drawing. Prefer a full before/after object inventory for the same document or layer, including offscreen objects. Otherwise require a fully visible, unobscured canvas with no hidden editable extent and permission to compare the entire canvas before and after. Capture only that area, within existing limits. A small crop can locate a tool, but cannot rule out an extra stroke elsewhere. Without adequate coverage or an independently verified drawing tool and canvas operation, offer a preview with no input. Losing coverage after mouse-down makes the result uncertain.

On macOS use the scoped controller. In Browser require a visible top-level drawing surface and a [guarded operation](#target-changes-between-checks) bound to that specific object. Verify geometry in document coordinates using the measured transform. Reject nonuniform scaling if equal on-screen deltas would produce unequal document sides. Never send OS-wide clicks or edit the page's drawing model. Arbitrary freehand recognition remains outside this change.

| Operation | Evidence required by the executor |
|---|---|
| `read`, `wait_for` | Return the scoped typed value, state, selection or public text. Wait only on a named condition. Absence requires a complete observation of the same container. |
| `activate`, `select_tool` | Require an absent-to-present transition of the named panel, a selected state on the right object or an explicit expected counter delta. An already visible unrelated label cannot prove a press. |
| `set_text`, `select`, `set_state` | Compare exact requested and observed values on the same object. Skip satisfied desired states. Require an unambiguous initial state before changing a switch. |
| `navigate`, `scroll` | Match the exact reviewed destination and document evidence, or the specified viewport displacement or named visible anchor within scope. |
| `draw_rectangle` | For a square require exactly one new rectangle, four right angles, equal sides and the approved corners within one logical point. For pixels require a clear starting region, one closed outline and no unexplained change anywhere else on the canvas. Allow only a calibrated antialiasing tolerance at the intended outline. Reject additional, removed or moved objects. |
| Explicit input only | For “press twice” a positive per-event controller acknowledgement can satisfy the requested input count. Record **Sent to app** only. This exception is confined to explicit independent user-requested inputs. The planner cannot request it or use it to justify a dependent action. |

A local verifier owns each allowed operation and predicate pairing. For an external effect, require matching confirmation evidence about that exact recipient, payload or object. Report only what the app shows. A generic toast, page change, elapsed time or planner narrative cannot prove delivery or persistence. If no proof is available for a required result, stop and explain the missing evidence.

### Read-only routes in the internal build

An exact question about one switch supplies the final selector, optional
container and required state read. Use available evidence first. If the
native window exposes a named group and just one actionable, unselected
tab, offer that selection for review with the exact read. Inert labels,
anonymous window chrome and read-only panel decorations can coexist with
the tab. During settling allow only added anonymous read-only wrappers
while preserving every existing control. Do not infer an effect
from the name or treat that selection as proof of the requested answer.

When a route still needs inference, [the compact planner](../src/computer/planner/read.rs)
asks only for navigation or a clarification. Before sharing, filter both
text and optional layout to the same eligible controls and flag omissions.
Require a unique actionable first hop. A later browser link is conditional
on fresh appearance and destination review. Expand the reply into the
version 1 plan locally, including the original switch and required outcome,
then use the normal decoder and executor. Model choice, reasoning settings,
approval and maximum call count stay unchanged.

If a verified selection reveals a single new tab in the matching group
instead of the requested switch, a local revision can replace the repair
call. Only a final exact switch read qualifies. Check that the panel remains
stable and the switch is still absent. Review the new selection and the
original read. Check the complete panel again before dispatch. Do not
resume a pending selection after losing that evidence, recurse into
further panels, change the intended switch or reuse the earlier grant.
This permits one additional reviewed selection when a new panel appears.

### Browser bitmap evidence

The page must already run the [bitmap editor](../src/computer/browser/editor/raster.js)
under the browser-enforced script policy. Flow never installs a handler in
an arbitrary page. An unknown handler, a painted tool label or the presence
of a canvas alone grants no operation. Bind one visible, editable surface,
the linked native toolbar, its selected tool, document, origin and transform.
Require local vision for the entire bitmap. Before input, compare a clipped
browser capture against the complete opaque black-and-white backing store at
1× or 2×. Reject taint, clipping, transforms and unsupported colors. The
limit is 1,048,576 logical pixels.

The isolated browser guard checks coverage along the drag, live pixel
identity, pending mutations and final frame age on every pointer event.
Only the page editor draws. After release verify a new full capture and
backing store against the exact centered outline, including every pixel
outside the stroke. A failed or uncertain result cannot trigger a retry.

For a compatible in-tab editor, serve a single inline script containing the
exact bytes of `raster.js` after the drawing board. Use the SHA-256 hash of
those bytes in the response's Content-Security-Policy header. The
[policy check](../src/computer/browser/lifecycle.rs) pins the allowed hash.
One supported policy has `default-src 'none'`, `script-src 'sha256-…'`,
`style-src-attr 'unsafe-inline'`, `form-action 'none'` and `base-uri 'none'`.
Use separate directives in the header. The
[surface checks](../src/computer/browser/vector.js) also require a single
board, no external styles or competing scripts, and no frames or links.
For example, the dimensions, surface name and ID can vary together.

```html
<div role="toolbar" aria-label="Drawing tools" aria-controls="art">
  <label><input type="radio" name="tool" value="rectangle" checked> Rectangle</label>
</div>
<raster-board contenteditable="true" aria-label="Draft"
  style="display:block;touch-action:none;width:320px;height:220px;background:white">
  <canvas id="art" aria-label="Canvas" width="320" height="220"
    style="display:block;image-rendering:pixelated"></canvas>
</raster-board>
```

### Target changes between checks

Maintain a monotonic **scope generation** in each adapter, separate from the plan revision and frame number. Subscribe before the first observation. Tag reviews, pending disclosures, handles and permits with the generation. A target change invalidates the old generation immediately, even on A → B → A. Do not advance it for an unrelated clock or label. A declared transition consumes its permit once and suspends the next step until the exact expected destination is verified. Any other transition revokes the remainder. Discard late results.

- **Native.** In the controller observe app termination, target focus and window changes, sheet presentation and document replacement. Combine notifications with process lifetime, retained AX identity and live Window Server checks. Distinguish Flow's own review focus from a switch to another target. Recheck after returning focus, even if the bounds match. A missing required observer or unstable document identity disables grouped work that relies on it.
- **Browser.** Give [pipe.rs](../src/computer/browser/pipe.rs) a single continuous reader. Route replies by session and request ID. Process lifecycle, navigation including same-document routes, tab and execution-context changes in order even during review. Observe replacement of the bound node and its ancestors inside the isolated world. Record invalidations before waking a waiting caller. A disconnected observer, queue overflow or unknown event continuity invalidates outstanding authority.
- **Final guard.** Drain pending invalidations before sharing and immediately before dispatch. For DOM actions recheck the pinned context, object, parent, destination, visibility, enabled state, hit test and pending mutations in the same synchronous [isolated-world call](../src/computer/browser/dom.js) that acts. A screenshot followed by a separate coordinate dispatch has a race. Require object-bound delivery with a fresh guard on every event, including drag segments. If an operation needs unguarded browser pointer input or a bitmap can change underneath the same DOM node with no reliable version, keep it read-only or offer guidance.

Equal snapshots cannot prove uninterrupted identity. If observation cannot cover a material change, withhold that capability. An event detected after possible input stops further work and leaves the effect unresolved until proven. No adapter can retract input or data already handed off.

## Local visual grounding

**Decision.** Add a local way to locate controls and prove outcomes in the same release. Keep the planner schema semantic. A model can name a tab, tool or row. It cannot select the source of evidence, request a larger capture, lower the proof requirement or send a point to click. No app-specific sequences, stored control locations, model server or extra installation. Flow Tasks and Browser use this path. Buttons retains its strict AX press contract.

### Decide when to look

Run this decision for **each missing fact**. A window can have a normal AX toolbar, a custom canvas and a normal status field. Resolve the toolbar and status through AX. Inspect pixels only for the missing canvas evidence.

| Result of local inspection | Allowed next step |
|---|---|
| Unique control and sufficient evidence | Stay on AX or DOM. Do not create a capture session, initialize Vision, load a detector, contact a provider or add another wait for binding. |
| Valid inspection with a known container that omits labels, children or state | Classify as `sparse`. Require task-local permission and an approved surface before inspecting pixels. Separately establish which operations, if any, can receive input. |
| Multiple known controls, a disabled control, conflicting state, failed inspection, a truncated tree, incomplete sensitive-text checks, denied permission or a protected surface | Resolve an ordinary ambiguity with the person, otherwise stop. No visual bypass. An omitted entry in a shortened planner outline is not a sparse tree. |
| Previously bound object disappeared or a dispatch might already have occurred | Apply [recovery](#when-something-changes). Never convert an attempted AX or DOM action into a pixel retry. |

Add **Use local vision** next to the selected target. At submission the person can authorize local inspection of that target for this task, including named future panels within the same scope. Without that permission, offer a local choice before capture. Separate this from **Share image with planner**. Offline can use local vision. Turning it off cancels work, purges the evidence and invalidates the affected review. No persistent permission in history or sync.

The review marks each allowed visual step, its container, intended effect and required proof. Draw a click-through outline for a current match. Describe future matches by role, label and parent until they appear. A permitted future match within that scope needs no extra approval. Switching a structured-only step to vision, expanding a crop outside the agreed surface or changing the intended effect requires a new review before input. A visual read with prior local inspection consent never dispatches input.

For example, use the [same proposal](#proposal-contract) for both versions of the settings fixture. The sparse version binds the Settings button to a named navigation strip and the Notifications tab to the panel that appears. The executor derives a local binding for each step. No screenshot, visual coordinates or recognition results are required in the model response. If a task needs planning, the original goal and permitted structural metadata are its inputs. Lack of a label in that metadata never authorizes sharing the pixels.

### What can authorize input

The adapter must supply a **specific operation on a live object** independently of the image. Record the object and parent identities, available operation, expected effect, scope generation and proof source in the reviewed binding. Recheck them at dispatch. Vision can resolve the label on an unlabeled item, distinguish its location or supply a missing readback. It cannot promote a generic press into a selection or establish that a canvas is a drawing tool.

| Operation | Minimum evidence before input |
|---|---|
| Select a tab or tool | A selectable item belonging to a structured, selection-only group and a way to select that item directly. Prefer the selection operation to a coordinate click. A generic AX press, a page-supplied role or an arbitrary click handler alone is insufficient. |
| Navigate | An independently bound in-window selection or an exact public destination reviewed by the user. Use the browser's scoped navigation operation for a known URL. Never invoke an opaque script to discover its effect. |
| Draw | A stable document, an identified editable drawing surface, independent structured evidence of the active tool and its drag operation, a guarded input path and complete before/after coverage. A rectangle icon above a generic bitmap is insufficient. |

Only advertise capabilities the adapter actually supports. Trust the selected app to honor its native operations. A malicious app can misrepresent their effects. Treat page content as untrusted. A matching screenshot, recognition score, user pick or planner assurance cannot substitute for the required operation. For indistinguishable controls with hidden effects, both receive zero input. Offer a local read, a click-through highlight or handoff. After the person acts, review any remaining work against a new observation.

### Capture and identify a control

1. **Bind the surface.** Require a complete privacy-screened inspection and a unique, visible, nonprotected parent. Check target identity, layout, visibility and permissions on both sides of capture. Refuse covered regions, modal overlays, ambiguous z-order, untrusted embedded content and surfaces that might contain protected input. A screenshot alone cannot establish what is in front. Exclude Flow's overlay and cursor. Discard the result if the checks no longer agree.
2. **Capture locally.** In [capture.rs](../src/bin/control/capture.rs), reuse the ScreenCaptureKit single-window filter and [capture checks](../src/bin/control/mod.rs). Keep the existing pixel cap. Process the authorized crop in memory in `flow-control`. Constrain capture to the approved region where possible. If obtaining it requires a full window, require permission for that whole window and crop before recognition. Never crop a desktop image. Avoid the current PNG and base64 round trip for native recognition. In [Browser](../src/computer/browser/page.rs), use the session's own [clipped screenshot](https://github.com/ChromeDevTools/devtools-protocol/blob/master/pdl/domains/Page.pdl) within the visible top-level viewport. Recheck the pinned tab, loader, origin and context. Reject subframes, cross-origin overlays and offscreen content. Decode locally with bounded dimensions and bytes.
3. **Find candidates.** Look first in the named row, current panel or changed region inside the allowed surface. Use [Vision text recognition](https://developer.apple.com/documentation/vision/recognizing-text-in-images) in fast mode and [contours](https://developer.apple.com/documentation/vision/vndetectcontoursrequest) to pair whole labels with control boundaries, rows, tab strips, toolbars and switch tracks. Use accurate recognition on a small ambiguous label within the deadline. Normalize text exactly as for AX. If the initial crop cannot establish uniqueness, inspect the rest of the approved parent once or stop. Never silently widen the search to another window.
4. **Handle icons locally.** Include an optional on-device icon matcher in this change. For a bounded toolbar, compare candidate shapes with simple geometric tool symbols or a same-task example explicitly picked by the person. Use Vision feature prints and [distance comparisons](https://developer.apple.com/documentation/vision/vnfeatureprintobservation/computedistance%28_%3Ato%3A%29) only to rank close candidates. Load this matcher lazily. No external weights, personal training data or background model process. If an unlabeled icon has no corroborated meaning, show numbered outlines for a choice or hand off. Do not infer a destructive command from visual similarity.
5. **Qualify a single hit.** Require all of identity, context, operation-specific geometry, an unambiguous safe interior point and a live hit on the same parent. Identity requires the exact label or a deliberate local pick. Context must distinguish the intended row or group. Geometry must establish the relevant control pattern, such as a tab in a tab strip. Inset the hit region by the measured coordinate uncertainty and reject overlap with a neighbor. Require exactly one eligible candidate across the parent. Matching text twice, two model votes or a high confidence score cannot replace missing evidence.

Store each candidate only in memory with `session, revision, step, observation, surface, capture time, transform, bounds, anchor, role, evidence kinds`. Keep a small reference crop for the current decision only. Map Vision's normalized coordinates to top-left crop pixels, invert the vertical axis once, add the crop offset and apply the measured pixel-to-point or pixel-to-CSS transform. Test nonzero origins, zoom, scroll and per-display scale. A device scale assumption is insufficient. Validate the rounded point and the whole path for a drag.

### Recheck and verify

- **Before input**, acquire a new scoped frame after focus or approval, compare the target, parent, neighboring controls and transform with the reviewed evidence and repeat the live hit test. Check current occlusion, privacy, takeover and cancellation at the last safe point. A new modal, changed role, moved row, zoom, scroll, replaced document or mismatched generation invalidates the old binding. An unrelated animation may be ignored only outside the target and all its anchors.
- **Dispatch through the same permit.** Use [the independent operation](#what-can-authorize-input) for reviewed routine panel navigation, tab or tool selection, or an approved rectangle drag. A visual-only switch may be read, never toggled. Keep sensitive actions and text entry outside visual dispatch. Never fall back to an unconstrained coordinate command.
- **After input**, use a frame or structural observation obtained after the event finishes. Check a different fact from the one that selected the target. A tab requires the new selected state and expected panel heading. A tool requires its selected state and the prior tool's deselection or an independent matching tool indicator. A switch read requires a unique row and explicit state text or a known track and thumb pattern with corroborating state evidence. Reject color alone, conflicting cues, mixed states and unfamiliar layouts. A square requires the preimage and the new contour or object proof above. The verifier cannot reuse a detector score, the target's mere presence, a changed pixel count or the input-only exception as proof.
- **Stop on uncertainty.** A missing receipt is terminal. After acknowledgement, observe within the existing verification deadline. An unrelated change may trigger another read. It cannot clear the ledger. Missing proof ends in **Sent to app · check result**. Do not ask a planner to interpret the image or try another click. A planner repair is possible only for a separate, known-safe change before dispatch under the existing repair rules.

### Speed and privacy limits

Use a single cancellable recognition job per task. Keep the latest frame and one before-image only. Reuse a just-verified crop for candidate discovery, never for the final preflight or postcondition. Restrict change detection to the target and its evidence regions. For drawing, that includes the complete editable surface. Reuse unchanged label boxes within the same layout generation only after comparing their regions and full parent context. Flush on a scope, layout, permission or revision change and on exit.

Start with a proposed **150 ms** budget per local lookup, including capture, and **100 ms** maximum frame age at dispatch. Measure elapsed time on a monotonic clock from lookup start and from frame acquisition respectively. Use capture request start as the conservative frame time when acquisition time is unavailable. Do not restart the lookup budget for a second crop, accurate OCR pass or optional icon comparison. Check both limits and the step deadline separately. An expired lookup, stale preflight or unavailable required detector stops input. Discard late callbacks. During verification use the existing cancellable settling deadline without another dispatch. These limits are ceilings, never added sleeps. Validate them against [S1–S3](computer-use-acceptance.md#proposed-speed-gates) and measure cold starts independently.

Use synthetic labeled crops to calibrate supported control patterns, languages, minimum separation and ambiguity cutoffs. Freeze the calibration before evaluating held-out layouts. Unsupported patterns abstain. Count recognition passes, frame age, latency, failures and abstentions separately from planner calls. Keep pixels, recognized content, fingerprints, bounding boxes and exemplars out of provider context, repair requests, history, sync, disk caches and telemetry. Return only sanitized evidence and short-lived highlight bounds to the local session. Render requested readouts in the local UI only.

## Approval policy

Evaluate policy over the normalized effect, actual target, arguments and surrounding context before review and again just before input. Use the strictest applicable row. Neither the planner nor an on-screen instruction sets risk. Capability checks apply even with individual review enabled.

| Classification | Examples | Decision |
|---|---|---|
| Block or hand off | Privacy Shield match, secrets, sign-in, payment details, OTP, OS authorization, disabled safety checks, unknown target or consequence that cannot be described | No automated action. Withhold protected observations. Explain what the person must handle. |
| Sensitive | Send, submit, share, publish, buy, delete, overwrite existing work, install, change persistent settings, permissions or security | Show exact current target, old and new values, recipient, payload and amount or destination as applicable. Ask immediately before effect. Protected prompts always take precedence. |
| Sensitive scope change | Switching apps, opening a destination outside the approved origin or window, or granting control of an additional target | Require an explicit review of the destination at the transition. Rebind before further work. No implicit sharing across scopes. |
| Routine | Reviewed in-window navigation, a declared same-tab and same-origin page transition, selection, ordinary reversible edits to an empty draft, supported drawing, requested benign presses with known purpose | Cover under one plan approval. In individual mode ask once per dispatch. |
| Inspect | A local lookup, rebind, wait, readback or already satisfied condition within scope | No input and no approval prompt. |

Classify the effect behind Enter, a shortcut, a form button and a click identically. Examine role, form owner, actual destination, nearby context, current data and capabilities. A friendly name or absence of danger words is insufficient. If a custom control conceals its effect, stop. A raw pointer command or shortcut that cannot be bound to a known operation belongs outside a grouped plan. Offer an independently reviewed single input only when its effect can be described safely. Keep standalone Undo and Redo separate.

**First possible effect.** The current [browser fill](../src/computer/browser/dom.js) fires input and change events. A page can transmit the value before Submit. Treat a fill as routine only when the adapter can establish draft-only semantics. An empty field, no visible submitter or absence of inline handlers is insufficient. For known automatic submission show the exact payload and destination before the triggering edit and consume the submission once. Reject a later duplicate Submit. If the recipient, timing or effect cannot be established, hand off before typing. Apply the same rule to native edits, blur and keyboard shortcuts.

If the observed action is more consequential than reviewed, revoke the old grant and show the change. A planned sensitive checkpoint pauses only that operation. After a verified effect continue the unchanged routine remainder. Denying a step discards dependent work. Never silently skip ahead.

### Session and decision protocol

- Extend the private JSONL [request](../src/desktop.rs) for `start`, `browser` and `computer` with `protocol: 2`, mandatory `review_mode: plan | action` and optional pinned window selection. Keep a strict v1 parser with its original step reviews for old callers. Reject unknown versions, malformed v2, unrecognized fields and mismatched responses. A v2 client cannot downgrade a submitted task or translate a legacy token into a plan grant. Verify controller capability during health check before issuing v2 input.
- Add `local_vision` to v2 `start` and `browser`, default false. The existing `vision` option controls planner images only. Bind inspection consent to the selected surface before any local capture. Record the allowed evidence sources for targeting and verification separately in each immutable review row. Include the reviewed parent and maximum extent. A v1 request, old helper or absent flag cannot authorize local visual input.
- Use a private `inspect_visual` request for native lookup and verification with an observation generation, parent, bounded region, selector, proof kind and remaining deadline. Return `match`, `ambiguous`, `no_match` or `blocked` with sanitized evidence. Issue a one-use candidate handle bound to the current snapshot for a unique match only. The guarded `act` consumes the handle, repeats the final capture and computes the point inside the controller. A stale handle cannot become a raw pointer request. Keep the equivalent browser handle inside its tab adapter. Neither handle is sent to Swift or a planner.
- For v2, Rust sends `review` with `session, revision, prompt, kind, token, expires_in_ms, scope, rows, current, reason`. Kinds are `share`, `plan`, `action` and `sensitive`. Rows carry ordinal, operation, display target, effect, values, proof and classification. Corrections display completed work and the changed remainder. Use `question` for a choice, `progress` for the cursor and evidence, and terminal `result`, `cancelled` or `error` with an explicit outcome and per-step receipts. Keep existing undo updates separate. Validate size, row count, prompt type and allowed transitions at both ends.
- Swift returns `decide` with the same `session, revision, prompt, token` and `decision: approve | deny`. It cannot send edited rows with a decision. Keep `answer`, `pause`, `resume`, `replan` and `cancel` distinct. Bind answers and corrections to the current session and revision. Accept Stop even during a stale review. Continue guarding each new decision by prompt UUID and the double-click interval. Do not reuse a pending click, keyboard repeat or transcript.
- Rust creates an unpredictable, single-use prompt token tied to the stored review and monotonic deadline. Consume it before acting. Reject duplicate, stale, expired or out-of-order replies. An approval stores only in-memory authority over this immutable revision, target and allowed transitions, sharing limits, ordered arguments, expected effects and count. Expire at task end or 5 minutes after approval, whichever comes first. Renew only through fresh review. A separate sensitive approval cannot extend plan lifetime.
- To dispatch, consume one step permit with the reviewed scope, current identity, step ordinal, current observation generation and takeover sample. Serialize input. Never queue a batch at the controller. The adapter must reject stale, repeated or wrong-session permits before input. Opening a second task, reconnecting a helper or restoring history can never recover permission.

## Execution and recovery

1. **Resolve.** Inspect the latest scoped state. Reuse a just-verified observation to choose a candidate, then perform the final live check. Recalculate the risk and required evidence. While an expected control is pending, observe locally without asking the user or planner. Discard stale work by session, revision and observation generation even on A → B → A changes.
2. **Arm.** After a deliberate review gesture establish a fresh hardware count baseline. Check for intervention throughout active execution, including waits, the gaps between actions and the adapter's last safe point before input. Do not reset the baseline between automatic steps. While awaiting a person's decision, disarm input and revalidate the reviewed state and capture a new baseline on acceptance. Test physical and synthetic events separately. If reliable takeover detection is unavailable, disable grouped execution.
3. **Dispatch once.** Check cancellation, remaining time, permission, baseline and target again. Before writing to a pipe, mark the tuple of task, ordinal, semantic target, intended effect and arguments as attempted. Distinguish `rejected_before_input`, `acknowledged` and `possibly_sent`. An I/O failure after a possible write, crash or timeout is `possibly_sent`. End immediately with **Action unconfirmed**. Never reconnect and replay. Keep the ledger across revisions and match effects even when control references change.
4. **Verify.** On acknowledgement read immediately. Prefer change notifications where available, else use cancellable backoff of 20, 40, 80 then at most 160 ms between reads. Bound ordinary settling to 2 s, page navigation or launch to 5 s and an explicitly reviewed wait to at most 5 minutes, all clipped to the task and grant deadlines. Propagate remaining time into blocking controller, browser and planner calls. A timer, busy indicator or unrelated edit can trigger another read only. If promised evidence never arrives, end with **Sent to app · check result**. Do not repair, retry or run a dependent step.
5. **Advance.** Record satisfied, verified, input-only, denied, blocked, cancelled and uncertain outcomes separately. Count intentional repeated presses as distinct reviewed ordinals. Preserve verified edits and eligible undo receipts as work progresses. A verified result needs every required predicate, including the final goal. A partial result lists what was verified, what may have happened and what never ran. Stop does not roll work back.

### Interrupting active input

The current [controller loop](../src/bin/flow-control.rs) reads one request at a time. A Stop queued behind a [drag](../src/bin/control/events.rs) can arrive after mouse-up. Make interruption a v2 capability and test the [real transport with a fake input sink](computer-use-acceptance.md#execution-races) before enabling sequences.

1. **Separate the interrupt path.** Keep ordinary JSONL for commands. Give each parent and child pair (Swift to Rust, Rust to controller) a private preconnected socket for revocation and cleanup acknowledgements. Close unused copies at launch so parent loss produces EOF. Use a dedicated reader independent of the command worker, UI writer, bounded inbox and journal. Negotiate support at startup. If this path is unavailable, withhold grouped execution and multi-event gestures.
2. **Revoke immediately.** Stop, Escape, pause, speech onset, a correction, takeover or parent loss disarms input. Invalidate the session's current cancellation generation atomically at each receiver and propagate downstream without waiting for a reply. A blocked write closes the channel. EOF or malformed framing revokes all outstanding permits. A permit carries the session, revision and cancellation generation. A late command cannot rearm it. Only fresh review can authorize a new generation. Browser operations observe the same cancellation state.
3. **Stop between events.** At the last safe point before each press, motion, key or browser operation, check the generation, deadline, hardware count and live target binding. A PID alone cannot bind a window or document. Keep a per-permit record of synthetic inputs held down. The input worker alone owns cleanup, including on normal completion. On interruption suppress the remaining events and issue exactly one matching release per held input through the original bound channel. Never move the pointer back, press again or release a person's own inputs. Withhold gestures that lack a safe release path. A release itself can commit a partial drag.
4. **Bound teardown.** Return a cleanup receipt tied to the permit with `never_started`, `released` or `unconfirmed`, plus any partial delivery. A release receipt says nothing about the app's result. Start a proposed 250 ms cleanup deadline on revocation, within [Swift's outer timeout](../desktop/FlowTask.swift). Wait only while cleanup is outstanding, before dropping the [controller](../src/computer/native/controller.rs) or [killing its group](../src/process.rs). On EOF clean up even if the parent cannot receive the receipt. Forced exit, a missing receipt or an unsafe release leaves the input state unknown. Tell the person what may still be held and what may have happened. Never retry or resume an interrupted sequence.

### When something changes

| Event | Next action | Planner and approval |
|---|---|---|
| Expected page or panel, delayed enablement, changed snapshot number with stable identity | Re-observe, verify the reviewed transition and bind locally | No new request or prompt |
| Two candidates, missing referent, stale visual pick | Freeze, show only scoped candidates, accept a fresh choice, re-observe | No AI. Choice supplies identity only. Review the revised remainder. |
| Unexpected in-scope obstacle before any input for that step, all previous effects resolved | Revoke authority, increment revision, keep verified prefix. Try a local correction first. | At most one repair within existing sharing consent. Show the difference and ask once for the revised remainder. |
| Unexpected app, window, document or origin change, changed provider, disclosure, permission or sensitive destination | Discard the pending review and stop sharing. Require a new explicit selection or handoff. | No automatic planner call. Obtain required scope and sharing decisions before a new review. |
| Pause, takeover, speech onset, user correction | Freeze dispatch, invalidate the prompt and outstanding work. Preserve the ledger. Show any input already attempted. | Wait for explicit resume or an edited submission. Observe and review remaining work afresh. |
| Missing receipt, unresolved effect, second surprise after repair, denied revision or exhausted budget | End with evidence and manual next action | Zero retries or recovery calls |
| Stop, Escape, pane exit, parent loss or closed pipe | Revoke, cancel outstanding work, clean up owned processes and session data | No automatic resumption |

For repair, send only the approved goal, a minimized current observation, the unmet condition, verified facts and remaining budget to the **same** provider. Do not send an action log, grant or sensitive payload. Run the same validator against the new suffix. Reject replayed effects, wider scope or a change to the user's goal. An offline session stays local. If authorization did not cover a repair request, ask before sharing. Never replan across an uncertain dispatch, even if the model suggests a different means to the same end.

For continuous speech, revoke input at speech onset over the [independent interrupt channel](#interrupting-active-input). Then notify the ordinary Rust inbox. Keep input frozen while a correction draft is pending, including after transcription finishes. Discarding a draft or detecting noise grants no permission. “Pause task” and “stop” remain interrupts. An edited goal needs explicit submission. Ignore late speech, planner, overlay and review events from superseded revisions.

An OS call already handed off may finish. Report that uncertainty. Discard late provider results even if a server continues computing after cancellation.

## Delivery order

Use one integration owner. Packages 1 and 1a agree on the protocol and fixture traces first. Packages 2–5 can then proceed concurrently against those fixtures. Assign each file to just one owner through integration. Paths below are relative to the repository root. Add tests alongside each change.

| Package | Owned paths and concrete changes | Exit evidence |
|---|---|---|
| 1 · Session and policy | `src/computer.rs`, new `src/computer/plan.rs` and `plan/`. Define proposals, evidence sources, scoped visual consent, adapters, deadlines, decision state, typed receipts, revocation policy and the sole permit issuer. Add paired structured and sparse JSONL transcripts, synthetic frames and clock tests under `tests/fixtures/`. | Replay correct, denied, uncertain and stale traces. No dispatch without an in-scope permit. |
| 1a · Interruption transport | `desktop/Bridge.swift`, `src/computer/runtime/inbox.rs`, `src/takeover.rs`, `src/computer/native/controller.rs`, `src/bin/flow-control.rs`, `src/bin/control/events.rs`, new `tests/interrupt_transport.rs`. Own the [interrupt protocol](#interrupting-active-input) end to end, including handshake, controller entry point, listener lifetime, event guards, releases and teardown. Expose one revocation interface to the session, browser and desktop owners. | A10 and A22 over actual private channels with fake input, including a full ordinary command queue and forced shutdown. |
| 2 · Planning | `src/computer/planner.rs`, `planner/local.rs`, `planner/tests.rs`. Replace the single-step instruction for v2, validate complete proposals, project minimized context, check the selected provider only after local compilation and enforce budgets. | A1, A2, A9 and A11 with fake CLI and loopback. No request on exact commands. |
| 3 · Native and Buttons | `src/bin/control/` except `events.rs`, `src/computer/native.rs`, `native/` except `controller.rs`, `src/computer/runtime.rs`, `runtime/{action,target,launch,undo}.rs`. Extend snapshots, add native guarded capture and one-use visual handles, compile exact commands, adapt the controller and route desktop Buttons through the same session. Preserve the separate CLI path. | A1, A4, A6–A8, A10, A15–A21 and A23–A27. Native identity, scale, occlusion, interrupted drag and lost reply fixtures. |
| 3a · Shared local recognition | New `src/visual.rs` and `src/visual/`, linked from `src/main.rs`. Package 1a wires the same module into the controller entry point. Use one Rust implementation of region mapping, Vision requests via the existing macOS bindings, optional icon matching, evidence validation, time limits and cancellation. Keep permission, acquisition and input in the adapters. | A15–A21 with real local recognition on synthetic images and deterministic fake recognition for failure injection. No live screen needed. |
| 4 · Browser | `src/computer/browser.rs` and `browser/`. Split syntax from lookup in `command.rs`, preserve DOM identity, vector geometry and submit metadata in `dom.js`, add clipped captures, a continuous event reader and scope invalidation in `page.rs` and `pipe.rs`. Guard object-bound actions in one isolated-world turn and decline unguardable pointer input. Adapt to the common session and add a fake browser transport. | A2–A11, A13–A21 and A23–A26 against isolated fixtures including redirects, bitmap canvases, vector shapes and hidden forms. |
| 5 · Desktop | `desktop/{FlowTask,VoiceModel,Composer,WorkspaceView,TaskView,BrowserReview,Targets,WindowTools,ContinuousListener,ContinuousBar}.swift`, `desktop/tests/`, `desktop/test.sh`. Route all three surfaces through the v2 review model. Replace the one-action decoder assumption and Buttons index guessing. Defer provider validation until needed. Add the local preference, separate visual consent, transient outlines, selection, preview, result labels and interruptions. Update explicit Swift source lists. | A1, A3–A5, A10, A12, A15–A19, A22 and A26–A27 with fake bridge events. “Task complete” cannot hide an unverified effect. |
| 6 · Integration | `src/desktop.rs`, `src/computer/{history,listen}.rs`, `history/`, top-level `tests/` excluding `interrupt_transport.rs` and shared fixtures, release and product docs. Connect the three v2 operations, retire the separate desktop Buttons approval loop for v2, project safe history fields, verify undo and run the matrix. | All [deterministic gates](computer-use-acceptance.md#deterministic-checks), mixed-version refusal, release checks and latency report. |

### Integration and release

- In the fixture harness inject hardware counts at the same seam as the monotonic clock. Test both unchanged counts and deliberate takeover between capture, review, input and verification. Keep the production hardware check mandatory. Provide no desktop request field or runtime flag that disables it. Measure physical takeover only in opt-in trials.
- Preserve existing opt-in history and undo retention. Project only reviewed event categories, ordinals and outcomes for new events. Keep eligible old goals and undo records readable under current protections. No new stored grants, tokens, raw observations, plan arguments, screenshots, voice data or provider traces. Never sync task authority. Keep browser undo session-only, standalone inverse actions separately reviewed and watches notification-only.
- Add assertions for malformed v2, mismatched helpers, history off/on and redaction, corrupt preferences, old tasks, undo after partial execution and rollback. Exercise [Rust desktop](../tests/desktop.rs), [native](../tests/native.rs), [task history](../tests/task_history.rs), [Swift bridge](../desktop/tests/BridgeTests.swift) and [voice model](../desktop/tests/VoiceModelTests.swift) alongside the acceptance matrix. Require zero ordinary reviews after the first in a five-action routine plan.
- Run [all development checks](../README.md#development) on a clean export including the upstream audio fixtures. Run [S1](computer-use-acceptance.md#proposed-speed-gates) on the same hardware as a freshly measured baseline. Count calls, bytes, prompts, dispatches, cancellations, errors and per-stage time locally using case IDs only. Compare like-for-like outcomes. No weaker verification to meet a timing target.
- Keep v2 behind an internal build switch while integrating. Require the safety matrix, S1 and opt-in disposable real-target evidence for each enabled capability. Apply the [S2 human comparison and S3 visual checks](computer-use-acceptance.md#proposed-speed-gates) before rollout. An independent visual capability switch must disable local capture and invalidate affected reviews immediately, leaving structured tasks available. A failed safety check blocks release of the affected path. Leave unsupported capabilities unavailable and label unverified combinations.
- Ship desktop, helper and controller together in the same Flow Voice app. No engine adoption, standalone runtime or profile migration. Update [the current contract](computer-use.md), [roadmap](roadmap.md), README and [compatibility record](compatibility.md) with actual results, remaining gaps and the default only after testing. Follow [release checks](release.md).
- Roll back by stopping the task, discarding outstanding approvals and shipping the matched build with grouped execution disabled. Retain per-action checks, uncertainty protection and history compatibility. If protocol integrity is in doubt, disable execution until a matched bundle is installed. Never resume pending input from an earlier binary.
