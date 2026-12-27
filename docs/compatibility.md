# Flow Voice integration and verification

## Shipping boundary

Ship one `Flow Voice.app` with identifier `app.aihq.flow.voice`. The
[pin](../integration/source.lock) is the only source of the upstream
revision. The build uses the verified snapshot, without downloading a Hex
app or requiring any local Hex checkout.

| Part | Owner and boundary |
|---|---|
| Desktop | The source-built Rust executable `FlowVoice` owns the main loop, dictation, models, settings, Labs and Meetings. [Workspace entry points](../integration/desktop.patch) mount [SwiftUI](../desktop/Integration.swift) inside the main Rune window. Closing the window releases its tasks. |
| Data | Speech uses `~/Library/Application Support/aihqapp/flow/engine`. Commands use `~/.config/aihqapp-flow`. Meeting exports default to `~/Documents/Flow Voice Meetings`. Flow keeps its own privacy grants and URL scheme `flow-voice`. No automatic import of another app’s settings, history or secrets. |
| Recording | [Speech transport](../src/hex.rs) reads a private discovery file, checks the service process against the bundled executable and uses authenticated loopback API 2. Each recording has an owner token and a heartbeat. Live capture returns whole turns on this version. The file adapter invokes the same executable using CLI schema 6. |
| Workspace | The [JSON lines bridge](../desktop/Bridge.swift) runs the bundled [helper](../src/desktop.rs) over private pipes. A helper process owns a task, watch or recording. The [native controller](../src/bin/control/mod.rs) is also packaged. There is no original Flow runtime, Python server or separately installed Hex service. |
| Updates | The upstream updater, legacy app shutdown, legacy grant cleanup, automatic PATH link and standalone skill installer are excluded. The optional virtual microphone uses separate IDs and driver paths. No driver is installed on launch. See the [adoption and rollback procedure](../integration/UPSTREAM.md). |

## Local updates and macOS permissions

Earlier ad hoc builds used a code hash as their identity. Changing a signed
resource changed that hash. On the test Mac, replacing one such build
required granting both Microphone and Accessibility again.

[`desktop/sign.py`](../desktop/sign.py) creates a self-signed local development
certificate on the first build. The app, CLI, controller, annotation helper,
practice app and microphone driver each use a distinct, stable identifier with
that certificate. The script signs the staged bundle from the inside out,
checks the entire bundle and compares it with the previous build and any
copy in `~/Applications`. A mismatch with a previously certificate-signed app
stops the build before replacement.

Keep `~/Library/Application Support/aihqapp/Flow Voice Signing/` private and
intact. It contains a dedicated keychain, its unlock file and the certificate
fingerprint. The build locks the keychain after signing. Cleaning the checkout
or `target` leaves the identity in place. If signing fails, check the original
folder and its ownership before rebuilding. Losing the identity requires a
deliberate migration. Never commit or share this folder. The build does not
change macOS trust settings or privacy grants. Distribution signing and
notarization are separate release work.

For a local upgrade, finish any recording and quit Flow Voice. Replace the
installed app at the same path and open it in Finder. The first switch from
an ad hoc build may require one more approval in System Settings → Privacy
& Security. Verify Microphone and Accessibility, then test dictation and a
reviewed action on Flow Practice. Repeat with a changed build to check that
macOS retains both grants. Launching a test binary from a terminal can use
the terminal's permissions.

[`desktop/tests/rebuild.sh`](../desktop/tests/rebuild.sh) changes a resource
and recompiles a helper in a temporary copy. It checks both builds against
each other's signing requirements and checks that the helper cannot assume
the app's identity. It rejects missing, incomplete and unrelated signing
identities in a disposable home directory. The script checks signing
identity. Verify actual permission retention separately by launching the
installed app before and after an upgrade.

## What to test in the app

1. Finish **Flow Voice** microphone, speech model and macOS permission setup.
   In a scratch document, use the shortcut on General, speak one sentence
   and verify it appears once. Try a different model, restart and verify
   the selection. Another dictation app using the same shortcut can interfere.
2. Open **Ask** from the sidebar. Choose a trusted checkout, record a
   question about a real file and check the draft. Send, ask a follow-up,
   close and reopen the window. Open **Conversations**, choose the thread and check both turns.
   Choose a second repo and check that the original thread disappears.
3. Open **Computer Use → Flow Tasks → Open practice window**. Say “Click
   Blue, then click Green.” Reject once, then run and approve each action.
   Check the count and order. Pause and replan, show controls, test a watch,
   and stop while a step awaits review. No new press should follow Stop.
4. Say “Set Note to hello”. After it completes, open **Task tools** and use **Undo last** then
   **Redo**. Edit the field manually and check that a stale inverse is
   refused. Try **Task history** with each storage option, reopen, search,
   load a draft, then delete the test task. Reusing a goal cannot run it.
5. Use **Listen continuously** for two phrases separated by silence.
   Verify drafts, **End turn**, **Pause mic**, **Resume mic** and **Stop mic**.
   Say “approve” at a pending review and check it cannot authorize the action.
6. Choose **Browser**. Use a public test page, try links, forms, search, a
   second tab, back, undo and redo. **Finish** must close the temporary
   session. Avoid sensitive pages. See [operation limits](computer-use.md).
7. Return to **General** in the main sidebar. Toggle a harmless Lab, reopen it and
   restore the prior setting. In **Meetings**, import a test file and check
   the transcript and Markdown export. No meeting should trigger a task.

8. Click in a blank, editable field in a scratch document. With **Liquid
   Glass HUD** enabled and the classic and notch indicators off, hold the
   shortcut. Hover over the recording bar and click Pin next to Lock.
   Release and verify the first phrase. Switch to another app and dictate
   again. Confirm both phrases reached the same field once. Repeat with
   the menu bar action and test unpinning.
   Close that document. Check that the next phrase never goes to the other
   app. Unpin before using **Paste last** in a known destination.
9. In **Writing styles**, try a built-in style and inspect the global and
   per-app editor. Check that the same switches in Labs reflect each change.
   Restore the initial settings. In **Transforms**, try a multiline Jira
   draft, inspect it, copy, and clear the input. No issue is submitted.
   Select part of a sentence in a scratch editor. Use **Transform selection**
   from the menu bar, inspect the result and replace just the selection.
   Try again after moving the caret. A stale selection must be refused.
   Returning after leaving the pane should offer Copy only.
10. In a new disposable profile, verify **Keep recordings** and **History
    actions** start on. Check retention, dictate
    a new phrase and select the entry. Play and stop it. Try **Open in
    Transforms**. A different draft must be protected. Return to History
    and verify the original text. Restore the preferred retention settings.
11. Check the credits and Hex source link on **Labs** and **What's new**.
12. Choose an app mode with **Casual** and leave **Global** on Polished.
    Dictate in both a matching and an unmatched editor. Choose **Use
    global** in the mode and repeat. Check the mode survives a restart.
13. Create two Scratchpad tabs, switch and relaunch. Open one in
    Transforms. Save a custom prompt, preview, edit the instructions and
    verify the old result becomes unavailable. Confirm no automatic paste.
14. On two Macs, sign in to the same account with the same Google client.
    Verify sign-in and automatic restore, including a custom style and
    saved prompt. Edit on the second Mac and check the first. Relaunch,
    try an offline edit and sign out. Check the [sync guide](settings-sync.md)
    for local-only settings, concurrent edits and test scope.
15. In **Finish setting up this Mac**, check the model and permissions.
    Open an optional Lab and return through General. Verify its switch
    stayed unchanged, then choose **Check again**. Reopen after resolving
    any conflict. Sign out and verify the checklist is no longer shown.

## Evidence on Apple silicon

- The recording-bar test used the signed desktop, synthetic speech, the
  AX action on the real HUD button and a disposable Practice field. It
  preserved focus, inserted the transcript, applied Casual with Global
  still Polished and retained a WAV. The separate pin tests refused a
  stale click, changed selection and closed target. A separate run tested
  Play, Stop and Open in Transforms with fixture audio output enabled.
- Two scratch drafts and a saved prompt survived relaunch. An isolated
  provider fixture returned a preview. The test also opened and dismissed
  the Google sheet without a client. Settings schema, callback parsing,
  simulated Drive creation and restore data, and version checks ran
  offline. A subsequent private build completed Google sign-in and
  verified a live Drive upload. A same-machine profile restored all 188
  settings after Keychain access was approved. The interface language
  restored even when the destination followed the system language.
  The two-profile automated test used simulated Drive responses for
  per-app modes, vocabulary, custom prompts, offline edits and deletion.
  A separate [live Drive test](settings-sync.md#test-evidence-and-open-checks)
  verified creation, reverse edits and deletion of a TextEdit style and
  Jira prompt across three disposable profiles on one Mac. Two physical
  Macs and a live Codex rewrite
  remain separate checks. No live meeting or human voice was
  required for these tests.
- The signed app was installed at the existing path after matching
  designated requirements for the app and helpers. The relaunched listener
  reported Microphone and Accessibility ready, with a working controller.

- On macOS 27.3.1, we launched the authorized development build with
  Launch Services, rebuilt it and replaced it at the same path in
  `~/Applications`. The app's code hash changed and all six components
  kept their respective signing identities. The new process reported
  Microphone and Accessibility ready and the listener running on its
  first status check. Before and after replacement, the installed app
  started and cancelled microphone capture. The bundled controller also
  passed the synthetic speech test against a disposable window both times.
  This covers an upgrade with the same local certificate on one Mac.
- Two local builds passed deep signature verification with the same
  development identity. The rebuild test changed the app and CLI code
  hashes and verified identity continuity for all six signed components.
  A disposable profile on this build transcribed synthetic speech, released
  capture after cancellation and input closure, and used a local provider
  fixture to check that a named Ask conversation survived a process restart.
  The bundled controller acted on a disposable native window after approval.
- A fresh Git export matched all 1,953 pinned inputs by content and mode.
  The original ad hoc build passed deep signature verification and offline
  bundle checks. The live profile used copied model weights and synthetic
  audio. The desktop ran with a system-only PATH and a decoy upstream data
  directory. The helper matched Flow's own PID and executable. A separately
  installed Hex on the test machine was left alone.
- The main sidebar showed both workspace panes in a single standard window. We exercised Ask, Computer
  Use, Browser, the task history sheet, manual recording, continuous
  listening, return to settings, Labs and Meetings. Two synthetic turns
  through the capture stream generated drafts. The Labs import command
  produced a meeting transcript and Markdown with the expected words.
- On a disposable profile a synthetic voice command reached Flow Practice’s
  pinned Note while Flow Voice was frontmost. The stored History entry
  played and stopped, reopened in Transforms and left a different pending
  draft intact. In a disposable editor, a reviewed selection changed once.
  Moved selections, repeated replacements and vanished targets were refused.
  One cross-app task run missed focus. A separate complete run passed.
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

For the linked setup sheet, run `desktop/tests/live-setup.sh` with
Accessibility access. It uses a disposable offline binding without a
client or credentials. It checks the Labs cards, Ask, Computer Use, Meetings
and model picker in the original desktop window. A normal install also
needs an account check through **General → Settings sync with Google**.

For a two-profile sync run, use `desktop/tests/live-sync.sh`. This uses
two disposable engine profiles and replaces only Drive transport in the
sync coordinator. No account, grant or personal audio is required.

For the native pane checks, run `FLOW_TEST_PANES=1 desktop/tests/live-engine.sh`.
The opt-in test uses macOS Accessibility and English labels. It checks window
identity, the two credits, a Jira preview, prompt and Scratchpad files
and the Google sheet in a disposable profile. To exercise the recording
bar too, run `FLOW_TEST_PANES=1 FLOW_TEST_BAR=1 desktop/tests/live-engine.sh`.
That test brings Practice to the front and moves the pointer to the HUD.
It checks a named Pin action and verified focus before stopping recording.
`desktop/tests/live-tasks.sh` includes the pinned Flow Practice field test.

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
Use isolated engine and data directories and disable global shortcuts so the
test listener cannot intercept personal dictation. The Codex checks
send synthetic content, use provider quota and can create a session. Use
a disposable signed-in Codex profile for those tests.

```sh
export FLOW_ENGINE_PATH="$PWD/target/Flow Voice.app/Contents/MacOS/FlowVoice"
export FLOW_ENGINE_DIR="/absolute/path/to/disposable/engine"
export FLOW_DATA_DIR="/absolute/path/to/disposable/data"
"$FLOW_ENGINE_PATH" app --hidden --no-shortcuts &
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
