# Flow Voice integration and verification

## Shipping boundary

Ship one `Flow Voice.app` with identifier `app.aihq.flow.voice`. The
[pin](../integration/source.lock) is the only source of the upstream
revision. The build uses the verified snapshot, without downloading a Hex
app or requiring any local Hex checkout.

| Part | Owner and boundary |
|---|---|
| Desktop | The source-built Rust executable `FlowVoice` owns the main loop, dictation, models, settings, Labs and Meetings. [Workspace entry points](../integration/desktop.patch) open [SwiftUI](../desktop/Integration.swift) inside that process. Closing the workspace releases its tasks. |
| Data | Speech uses `~/Library/Application Support/aihqapp/flow/engine`. Commands use `~/.config/aihqapp-flow`. Meeting exports default to `~/Documents/Flow Voice Meetings`. Flow keeps its own privacy grants and URL scheme `flow-voice`. No automatic import of another app’s settings, history or secrets. |
| Recording | [Speech transport](../src/hex.rs) reads a private discovery file, checks the service process against the bundled executable and uses authenticated loopback API 2. Each recording has an owner token and a heartbeat. Live capture returns whole turns on this version. The file adapter invokes the same executable using CLI schema 6. |
| Workspace | The [JSON lines bridge](../desktop/Bridge.swift) runs the bundled [helper](../src/desktop.rs) over private pipes. A helper process owns a task, watch or recording. The [native controller](../src/bin/control/mod.rs) is also packaged. There is no original Flow runtime, Python server or separately installed Hex service. |
| Updates | The upstream updater, legacy app shutdown, legacy grant cleanup, automatic PATH link and standalone skill installer are excluded. The optional virtual microphone uses separate IDs and driver paths. No driver is installed on launch. See the [adoption and rollback procedure](../integration/UPSTREAM.md). |

## What to test in the app

1. Finish **Flow Voice** microphone, speech model and macOS permission setup.
   In a scratch document, use the shortcut on General, speak one sentence
   and verify it appears once. Try a different model, restart and verify
   the selection. Another dictation app using the same shortcut can interfere.
2. Open **Ask** from the sidebar. Choose a trusted checkout, record a
   question about a real file and check the draft. Send, ask a follow-up,
   close and reopen the workspace. Reopen the thread and check both turns.
   Choose a second repo and check that the original thread disappears.
3. Open **Computer Use → Flow Tasks → Open practice window**. Say “Click
   Blue, then click Green.” Reject once, then run and approve each action.
   Check the count and order. Pause and replan, show controls, test a watch,
   and stop while a step awaits review. No new press should follow Stop.
4. Say “Set Note to hello”. After it completes, use **Undo last** then
   **Redo**. Edit the field manually and check that a stale inverse is
   refused. Try **Task history** with each storage option, reopen, search,
   load a draft, then delete the test task. Reusing a goal cannot run it.
5. Use **Listen continuously** for two phrases separated by silence.
   Verify drafts, **End turn**, **Pause mic**, **Resume mic** and **Stop mic**.
   Say “approve” at a pending review and check it cannot authorize the action.
6. Choose **Browser**. Use a public test page, try links, forms, search, a
   second tab, back, undo and redo. **Finish** must close the temporary
   session. Avoid sensitive pages. See [operation limits](computer-use.md).
7. Return to **Dictation & settings**. Toggle a harmless Lab, reopen it and
   restore the prior setting. In **Meetings**, import a test file and check
   the transcript and Markdown export. No meeting should trigger a task.

## Evidence on Apple silicon

- A fresh Git export matched all 1,953 pinned inputs by content and mode.
  The ad hoc signed app passed deep signature verification and offline
  bundle checks. The live profile used copied model weights and synthetic
  audio. The desktop ran with a system-only PATH and a decoy upstream data
  directory. The helper matched Flow's own PID and executable. A separately
  installed Hex on the test machine was left alone.
- The main sidebar opened the shared workspace. We exercised Ask, Computer
  Use, Browser, the task history sheet, manual recording, continuous
  listening, return to settings, Labs and Meetings. Two synthetic turns
  through the capture stream generated drafts. The Labs import command
  produced a meeting transcript and Markdown with the expected words.
- Signed-in Codex successfully answered fixture questions in two separate
  repositories with distinct instructions, skills and untracked code. A
  named thread resumed across invocations. File speech through Codex and
  the Rust controller produced Blue then Green in Flow Practice.
- Flow passed 123 default Rust tests and all 16 opt-in Rust tests across
  separate runs. The Swift suites, native capture, practice and browser
  scenarios passed. Five live Chrome tests used temporary profiles and
  disposable pages. The local model provider used a fixture.
- In an isolated copy of 3.9.1 with the Command Line Tools fallback and
  Swift library search path, 4,897 desktop tests passed on the first
  completed run and 48 were ignored. Five failures passed separately.
  They covered Bluetooth timing, timeline cleanup, two processing socket
  resets and a meeting rename lock. Socket resets reproduced intermittently.
  All 218 capture library tests passed in the local release profile.
  Of 79 additional capture-core tests, 78 passed. The hardware H.264
  test's uncapped sample reached 9.04 Mbps, below its required 10 Mbps.
  The capped sample was 5.38 Mbps under the 8 Mbps target. A separate
  extreme-scrolling experiment exceeded that target. Do not promise
  bounded video size. No encoder code or thresholds were changed.
  One Flow listener test observed a heartbeat before cancellation on
  a repeat run. Eight further parallel suite runs, the full Flow suite
  and the packaged voice test passed. These counts describe this Mac only.
- Unverified areas include physical microphone quality, live calls,
  Bluetooth and virtual microphone hardware, Apple Intelligence, a second
  source upgrade and rollback, signed distribution and Windows. A real
  Chromium session cannot undo arbitrary server changes. Additional checks
  and planned features are tracked in the [decision map](roadmap.md).

## Live checks

Run the [development checks](../README.md#development) first. Use an unlocked
Mac with the Samantha voice, Accessibility and Screen Recording permissions,
and a supported Chromium browser. The engine test uses a disposable desktop
profile. Set `FLOW_TEST_MODELS` if Parakeet Unified English and its verification
receipt are stored elsewhere. The script copies speech models only.

```sh
desktop/tests/live-engine.sh
desktop/tests/live-tasks.sh
desktop/tests/live-Browser.sh
cargo test --locked --test browser -- --ignored --test-threads=1
cargo test --locked --bin flow-control -- --ignored --test-threads=1
cargo test --locked --bin flow live_open_verifies_the_owned_bundle_and_pid -- --ignored
```

For the following checks, open the built app with a working English model.
Use an isolated engine profile for the listening fixture. The Codex checks
send synthetic content, use provider quota and can create a session. Use
a disposable signed-in Codex profile for those tests.

```sh
export FLOW_ENGINE_PATH="$PWD/target/Flow Voice.app/Contents/MacOS/FlowVoice"
export FLOW_ENGINE_DIR="/absolute/path/to/disposable/engine"
"$FLOW_ENGINE_PATH" app --hidden &
cargo run --locked -- doctor --json
cargo test --locked --test listen -- --include-ignored --test-threads=1
cargo test --locked --test native -- --ignored --test-threads=1
cargo test --locked --test stock -- --ignored --test-threads=1
cargo test --locked --bin flow live_codex_synthetic_step -- --ignored
FLOW_TEST_CODEX=1 desktop/tests/live-tasks.sh
"$FLOW_ENGINE_PATH" quit
```

For each update, repeat both input paths, failure and cancellation tests,
the per-repository and target checks above and the upstream suites. Compare
permission prompts, device selection, latency, memory, meeting retention,
Labs availability and rollback using a copy of the previous profile. Record
untested hardware and regressions explicitly.
