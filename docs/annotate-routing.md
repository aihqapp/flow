# Annotate destinations

## What to use on Mac

Open a saved annotation from History or Captures, or edit a screenshot. In the editor, choose **Send to…**.

| Destination | Result |
| --- | --- |
| **Flow Ask · Codex draft…** | Review the edited image and any narration in Ask. For a recording, the menu offers **Flow Ask · Codex · Contact sheet…**. It takes up to four sampled frames from the selected range and the words in that range. |
| **OpenCode sessions…** | Load Hex’s usual session search. Choosing a session uses its existing send behavior. This is a direct send. |

In Ask, choose a Git project and open **Conversations** to select a thread or start a new one. Check the image and the named destination. **Attach to** adds the image and appends any narration to the existing question. Add or edit the question, then choose **Send to Codex**. **Discard** cancels a pending handoff. **Remove image** detaches the image and keeps editable text.

In the **floating Annotate capsule**, open the destination list or search for a completed capture. Click **Flow Ask · Codex draft…** above the OpenCode sessions to review the saved contact sheet and transcript. **Paste** still targets the current field. Return acts on the highlighted OpenCode session. Existing rules, active sends and queued deliveries retain their own controls. Opening a saved capture in Ask does not undo an earlier OpenCode send.

## Implementation and boundaries

- The [capsule patch](../integration/annotate-capsule.patch) checks the displayed package before loading and again before opening Ask. It accepts only the named contact sheet in the configured capture folder. It never opens the movie or uses a “latest” lookup. This action stays separate from OpenCode session IDs and rules.
- The [Flow patch](../integration/annotate.patch) and [editor handoff](../integration/flow_annotate.rs) apply to the staged desktop. The first menu waits for an explicit destination before starting OpenCode discovery. A late OpenCode response cannot replace the destination menu.
- The Ask path uses Hex’s edited PNG renderer or a contact sheet, capped at 1 MiB, and up to 64 KiB of narration. It carries no video, audio, original file path, clipboard data or OpenCode session token. A trim with no sampled frame fails closed. For an oversized image, reduce the selection.
- The [in-process bridge](../desktop/Integration.swift) stages the review in the same window. The [draft](../desktop/VoiceModel.swift) is bound to the reviewed project identity, conversation name and expected thread. Switching chats does not move an attached image. Drafts live in memory and changing projects clears the old project’s drafts.
- Only explicit Send gives the [desktop helper](../src/desktop.rs) an image. [Ask](../src/ask.rs) writes it in its private temporary directory, passes it as a separate image argument, then removes the temporary directory. A provider failure leaves the draft for review. The provider can retain content in its own session. [History](../src/ask/history.rs) restores text without opening image paths or reattaching images.
- [OpenCode](../upstream/hex/crates/router/src/opencode.rs) lists sessions and posts prompts through its service. [Codex](https://github.com/openai/codex/blob/main/codex-rs/exec/src/cli.rs) has a distinct resume command with an image option. Flow resumes only a [verified named binding](../src/ask/conversations.rs). This picker does not enumerate unrelated Codex Desktop or terminal chats. Computer Use planner preferences do not choose an Ask provider.

## Lowest-cost next step for more CLIs

Keep the editor responsible for **choosing a provider and producing a reviewed image**. Let each provider own **listing and validating its own sessions**. Reuse the Ask composer for another CLI only after it supports explicit thread IDs, project and account checks, attachment capability and a tested failure path. Offer manual Copy for other clients. Never infer a destination from a chat title, current terminal, last-used thread or different provider. No generic API or automatic routing across providers is implemented.

## Verification

[Voice model fixtures](../desktop/tests/VoiceModelTests.swift) cover a pending handoff, explicit attachment, unavailable or changed destinations, preserving a draft and switching conversations. [Desktop protocol fixtures](../tests/history.rs) exercise a fake Codex process, malformed or oversized input, stale IDs, temporary-file cleanup and text-only history. These tests do not require a live account.

For a manual check, use the capsule on a disposable capture, confirm the Ask preview matches the displayed capture and dismiss it. Start another capture during loading and check the stale result is ignored. Draw over a disposable still and compare the Ask preview to the edited image. Repeat with a trimmed recording. Switch between two chats before attaching, then again after attaching. Confirm only the chosen chat has the image and nothing leaves Ask before Send. With OpenCode unavailable, the Ask choice should still work. Check the OpenCode search separately without selecting a real destination.
