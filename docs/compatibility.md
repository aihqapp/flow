# Checking a stock Hex release

Keep the desktop installation independent. Flow has no dependency on a
Hex source checkout, patched binary, private settings layout or model files.

## Observations on macOS

The initial live checks used macOS on Apple silicon, Hex desktop and CLI
3.9.1, local API 2, CLI schema 6, Codex CLI 0.174.0 and Rust 1.100.1.

| Check | Evidence | Limit |
|---|---|---|
| Desktop | `doctor --json` reported matching versions, `serviceCapture: true` and `dictationPartials: false`. | This host advertises whole-turn capture. Partial transcripts can vary with host and model. |
| Ask | Synthetic speech through `hex transcribe` and real Codex answered the same question differently in two disposable Git repositories. Each cited the right uncommitted condition and included distinct root, subdirectory and skill references. | A passing fixture does not guarantee every project skill is discovered. |
| Named Ask | Two separate CLI processes used one Codex thread. The follow-up repeated a random label after its source file was deleted. Listing and forgetting the name worked. | The test used a temporary Codex home. Flow cannot detect every account or model change. |
| Computer Use | Synthetic speech through the installed CLI resulted in zero simulated clicks after denial and one after approval. With a real controller, an independent AppKit counter confirmed zero, then one. Closing the window before another approval prevented dispatch. | One standard window and one enabled button. A controller acknowledgement alone cannot prove the intended outcome in another app. |
| Stop | Subprocess tests interrupted review, target reinspection and an in-flight press. The CLI stopped its helper without a retry or a false success. | A controlled test peer supplied the delayed replies. A press already sent cannot be undone. |
| Microphone protocol | Loopback fixtures covered authentication, ownership, heartbeat, finish, cancellation and interruption. A separate simulated terminal run verified those actions at the CLI. | No physical microphone or live call test. File transcription and live recording are different paths. |
| Upgrades | Compared [3.9.0 to 3.9.1](https://github.com/anomalyco/hex/compare/v3.9.0...v3.9.1) at source level. The local API entry point and dictation route matched. Labs gained four entries, including two macOS meeting features. A simulated newer host with extra fields passed the v2 check. | Only 3.9.1 ran live. No install, rollback or cross-version guarantee. |

## Desktop companion checks

The local macOS build uses the same Rust capture, workspace and controller
code as the CLI. The UI communicates with the bundled binary over private
stdin and stdout pipes. Each operation has a separate process. Recording
and button review keep their process until completion or cancellation.

On macOS, the SwiftUI model and the packaged Rust helper were exercised
with synthetic speech transcribed by stock Hex 3.9.1. A loopback fixture
supplied those transcripts to the recording path. A real Codex follow-up
recalled a deleted random label after recreating the app model. The
installed controller pressed Blue in Flow Practice. Its Accessibility
counter independently reported one press after cancellation and a
subsequent approval. A separate check drove the packaged window buttons
through recording, draft review and submission with a fixture host and
disposable Ask provider. The physical microphone was not used.

The multi-step pass used synthetic “Click Blue, then click Green” through
stock Hex file transcription, a loopback capture fixture and the native
controller. After cancellation, a new review, approval, pause, resume and
the second approval, the independent Practice outline showed 2 and
Blue → Green. A stale approval did nothing. The Ask pass used real Codex
CLI 0.174.0 with a disposable home. Recreating the model twice restored
both complete question/answer pairs, including a follow-up after deleting
the source file. Only linked local exec rollouts are supported. Archives,
unrelated sessions, traces and incomplete turns are excluded.

The standalone runtime replaced the earlier interpreter adapter. The
Swift model drove Practice using the signed Rust executables. The
offline run cancelled without dispatch, pressed Blue, paused, replaced
the pending Reset with Green and a Note field edit, and rejected an
expired prompt. An independent second window confirmed focus, shortcut,
text input, pointer movement, single, double and right clicks, drag and
scroll events. A temporary application reported its own PID to verify
Launch Services opened the reviewed bundle. A separate live Codex run used synthetic speech
transcribed by stock Hex 3.9.1. The planner proposed two presses which
were independently checked through Accessibility. See [runtime
coverage](computer-use.md) for tested paths and limitations.

On the desktop a selected conversation has to retain the same Codex
thread ID. Refresh the sidebar after forgetting or replacing a link
elsewhere. The controller connection also records the resolved path and
file metadata. Reconnect after a helper update. Use only a trusted,
access-controlled install location. These file checks are not a signature
verification or a guarantee against replacement during launch.

For a manual pass, follow the [desktop steps](../README.md#use-flow-voice-on-macos).
Verify that recording cancellation preserves the original draft, a
follow-up resumes the correct thread, switching projects clears the
previous conversation, and closing Flow Practice before approval prevents
the press. Check the microphone and busy-host cases below separately.

## Upstream validation on 3.9.1

These results apply to the [upstream release](https://github.com/anomalyco/hex/tree/v3.9.1)
at `26e54a8`, separately from Flow's tests. Its TypeScript SDK passed
type checking and all 88 tests. The Rust checks used an isolated build
with audio disabled and Hex's fallback for unavailable Apple Intelligence.
The local Swift toolchain lacked the Foundation Models macro plugin.

The full Rust run reported 5,408 passed, 50 ignored and five failures.
The separate keyboard harness also passed. The two text-processing socket
tests, overlay hover test and scene isolation test passed on another run.
The hardware video test repeatedly measured an uncapped H.264 rate below
the fixture's expected minimum. The capped rate was within its limit.
These paths are outside Flow's capture and file-transcription calls.
Keep the upstream failures visible when comparing releases, especially
before depending on video capture for Annotate.

## Recheck on each candidate

1. Record the installed desktop version, CLI version, platform, model,
   channel and Flow revision. Use disposable profiles for update and rollback
   experiments. Keep a restorable copy of the prior profile.
2. Test the same Flow commit on the previous host and candidate. Verify
   the [desktop contract](https://github.com/anomalyco/hex/blob/v3.9.1/sdk/typescript/README.md#L174-L221)
   and [file transcription contract](https://github.com/anomalyco/hex/blob/v3.9.1/docs/cli.md#L225-L253)
   at the candidate tag. Review CLI version, capabilities, auth, lease,
   error behavior and retention. Unsupported schemas need review before
   changing version checks.
3. Run the offline suite and [live checks](#live-checks) below.
4. With consent, test `--voice` in a terminal. Verify initial capture,
   a hold longer than one heartbeat, finish, cancellation and Ctrl+C.
   Test a busy host, missing model, Bluetooth device loss and interrupted
   speech. Inspect whether text, clipboard, Paste last, History, audio or
   logs changed after restart. Confirm the user's other recording survives.
5. Compare the available Labs, device choices, meeting setup, recording,
   transcript, export and retention against the same stock release. Check
   idle behavior and opt-in choices. Do not enable features just to make a
   test pass. A meeting must never dispatch a command.
6. Record pass, failure or untested for each platform. Test rollback with
   the corresponding profile copy. Keep the previous known-good combination
   available if a required path regresses. A successful doctor report alone
   does not qualify a release.

## Live checks

Use macOS with the Samantha voice, a running Hex desktop, a downloaded
English model and a signed-in Codex CLI. The stock tests send synthetic
questions and fixture data to Codex and can use paid quota. Use a disposable
signed-in Codex profile for the named test because it creates a real session.

```sh
cargo test --locked
cargo run --locked -- doctor --json
cargo test --locked --test stock -- --ignored --test-threads=1 --nocapture
cargo test --locked --bin flow live_codex_synthetic_step -- --ignored
```

The native test uses the Rust controller built by Cargo. The test needs
Swift and an unlocked graphical desktop. A locked Mac can return an
empty Accessibility outline even if the helper passes `doctor`. Flow
stops before dispatch if this happens. The test creates a temporary AppKit
window and only approves an action on that fixture. It checks the click count on disk.
Both live test suites synthesize audio to files. They do not use a microphone.

```sh
cargo build --locked
cargo run --locked -- doctor --controller "$PWD/target/debug/flow-control"
cargo test --locked --test native -- --ignored --nocapture
cargo test --locked --bin flow-control -- --ignored --test-threads=1
cargo test --locked --bin flow live_open_verifies_the_owned_bundle_and_pid -- --ignored
desktop/build.sh
desktop/tests/live-tasks.sh
FLOW_TEST_CODEX=1 desktop/tests/live-tasks.sh
```

## Where to make changes

- [Desktop adapter](../src/hex.rs) owns discovery, capability checks,
  credentials, capture leases and cleanup.
- [CLI adapter](../src/hex/cli.rs) owns the file transcript schema and
  matching CLI check. File input can work independently of live capture.
- [Input](../src/input.rs) owns the terminal, timing and explicit review.
- [Desktop protocol](../src/desktop.rs) and [Swift bridge](../desktop/Bridge.swift)
  own the private JSONL transport. [VoiceModel](../desktop/VoiceModel.swift)
  owns the UI transitions. Keep Codex invocation, Buttons targeting and
  Hex requests in Rust.
- [Flow Tasks](../desktop/FlowTask.swift) sends reviewed goals to the
  [Rust runtime](../src/computer/runtime.rs). Its [planners](../src/computer/planner.rs)
  can only return proposals. The [controller](../src/bin/flow-control.rs)
  owns macOS Accessibility, input events and selected-window capture.
- [Ask](../src/ask.rs) and [Computer Use](../src/computer.rs) receive text.
  Neither depends on Hex's internal UI or settings.
- [Conversation storage](../src/ask/conversations.rs) validates provider
  events and binds names to workspaces and Codex thread IDs.
- [Native targeting](../src/computer/native.rs) checks the action and
  [controller transport](../src/computer/native/controller.rs) owns
  the short-lived helper process.

Collect only synthetic or redacted evidence. Keep discovery files, private
recordings, credentials and local project paths out of commits and issues.
