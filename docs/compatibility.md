# Flow Voice integration and verification

[Computer Use plan verification](computer-use-results.md) covers the
Swift workspace and its bundled Rust helpers. Protocol 2 uses fresh interrupt
state on resume, scoped focus receipts and separate planner layout consent.
Release checks and real-target evidence remain separate.

## Desktop conversation

**Start on desktop** opens one nonactivating panel in Flow Voice.
It uses the bundled microphone path, Silero and Flow’s selected local
recognizer. Switching on the microphone starts continuous listening in that
session. The end-of-speech guard starts at 500 ms of quiet. It extends
to accommodate longer speech and pauses within the utterance, up to 900 ms.
Speech onset can still interrupt immediately. No separate
benchmark model or speech service is bundled.

Protocol 2 still binds sessions, revisions, tokens and prompts. A routine
response is valid only for the current eligible action. Rust rechecks the
action and intervening input. An inspection can return a native guidance
rectangle, which the panel validates against the foreground process,
window and visibility before drawing. Coordinate metadata cannot authorize
a click. A pause during a revision change applies to the incoming revision.
The floating session uses its own policy. A critical step needs a fresh
on-screen decision for its current effect. The reviewed editor keeps its
existing review modes. See the [live evidence](skydive.md#current-checkpoint)
for the input, output and app coverage of the signed evaluation build.

[Desktop checks](../desktop/test.sh) cover synthetic speech, the disposable
panel, the interruption race and the Swift/Rust bridge. An independent
fixture records zero inputs for a read-only pointer request and two
ordered effects for a two-step routine request. These checks do not
establish live microphone accuracy, visual coverage across apps, or the
time it takes a person to finish the task. Use the [test instructions](computer-use.md#desktop-conversation)
with one signed copy of Flow Voice. Quit any other copy first because
all copies use the same identifier and local profile.

## Shipping boundary

Ship one `Flow Voice.app` with identifier `app.aihq.flow.voice`. The
[pin](../integration/source.lock) is the only source of the upstream
revision. The build uses the verified snapshot, without downloading a Hex
app or requiring any local Hex checkout.

| Part | Owner and boundary |
|---|---|
| Desktop | The source-built Rust executable `FlowVoice` owns the main loop, dictation, models, settings, Labs and Meetings. [Workspace entry points](../integration/desktop.patch) mount [SwiftUI](../desktop/Integration.swift) inside the main Rune window. Closing the window releases its tasks. |
| Data | Speech uses `~/Library/Application Support/aihqapp/flow/engine`. Commands use `~/.config/aihqapp-flow`. Meeting exports default to `~/Documents/Flow Voice Meetings`. Flow keeps its own privacy grants and URL scheme `flow-voice`. No automatic import of another app’s settings, history or secrets. |
| Recording | [Speech transport](../src/hex.rs) reads a private discovery file, checks the service process against the bundled executable and uses authenticated loopback API 2. Each recording has an owner token and a heartbeat. The staged Mac app can check a pause on an owned recording and transcribe interruptions on its local speech model. The file adapter invokes the same executable using CLI schema 6. |
| Workspace | The [JSON lines bridge](../desktop/Bridge.swift) runs the bundled [helper](../src/desktop.rs) over private pipes. A helper process owns a task, watch or recording. The [native controller](../src/bin/control/mod.rs) is also packaged. There is no original Flow runtime, Python server or separately installed Hex service. |
| Updates | The upstream updater, legacy app shutdown, legacy grant cleanup, automatic PATH link and standalone skill installer are excluded. The optional virtual microphone uses separate IDs and driver paths. No driver is installed on launch. See the [adoption and rollback procedure](../integration/UPSTREAM.md). |

## Shared CLI verification

- The [signed window test](../desktop/tests/LivePanes.swift) checked the
  appearance, notification and Google controls across eleven panes. It
  switched the theme on Home, restored it in Ask and opened Google sign-in
  over Transforms without a client. A linked test profile opened the account
  sheet and refreshed setup. Neither check signed in to a live account.
- General displayed the selected CLI and model before and after a change.
  The picker listed all six fixtures and reported the Kiro model count after
  refresh. [Adapter tests](../tests/cli_adapters.rs) checked per-CLI model
  overrides, Codex and Claude effort, and restoring the configured Codex
  defaults without editing the CLI's own configuration. Kimi uses its
  session default. Live model overrides were not exercised on paid accounts.
- The signed desktop discovered Codex, Claude Code, OpenCode, Kiro CLI,
  Kimi Code and Antigravity using a minimal macOS search path. Discovery
  checks executable files. It cannot establish account status, available
  quota, tool restrictions or model support.
- [Adapter tests](../tests/cli_adapters.rs) selected each of the six
  disposable CLIs in turn, then ran one-off Ask and Transforms in fresh
  helper processes. All six Ask fixtures rejected an implicit model
  override. The isolated Codex transform required the configured model.
  [Desktop tests](../tests/desktop.rs)
  rejected stale destinations, missing executables, invalid preferences and
  malformed meeting results. A text-only planner fixture proposed an action
  and waited for approval. A screenshot request for that CLI was refused.
- Ask progress is optional on the desktop bridge. The adapter fixtures
  checked the stage names for all six CLIs and kept tool input, output
  and partial replies out of progress events. [Codex tests](../src/ask/tests.rs)
  checked that repeated recognized activity extends the idle deadline and
  unrelated output does not. [Desktop model tests](../desktop/tests/VoiceModelTests.swift)
  checked the timer, cancellation and manual retry, including an attached
  image and a change of CLI.
- The Ask activity fixtures covered all six CLIs. Replayed tool IDs,
  failed calls and partial updates did not inflate the completed count.
  A burst of 90 commands, one search and one tool call reached the live
  display boundary with the same counts as the final summary. The Swift
  fixtures rejected stale counts and kept the breakdown on the current
  answer. Reopening a transcript restored only the conversation content.
- The [Ask renderer tests](../desktop/tests/AskMarkdownTests.swift) cover
  Markdown, narrow layouts and speech text. [Playback tests](../desktop/tests/AskSpeakerTests.swift)
  exercise multi-part replies, interruptions and stale callbacks.
  [VoiceModel tests](../desktop/tests/VoiceModelTests.swift) cover a
  reviewed voice follow-up and cancellation. The local chat fixtures
  switch between two conversations across helper restarts for each of
  the five other CLIs. They check project, executable and revision changes.
- Reopening the two original Codex sessions in the signed app showed
  distinct answers. The latest matched the original text byte for byte.
  Its headings, bold text, table and code block rendered in Ask. Playback
  started and stopped without opening the mic. A separate disposable
  trial used a Kiro fixture, macOS speech rendered to a buffer and synthetic
  input through the local model. The follow-up waited for review, received
  context on Send and reopened with the first turn.
- In the signed app, real Codex recalled a detail from a prior answer
  and repeated two words from the next turn. The Mac played the reply
  aloud and Ask reopened the microphone. The initial acoustic trial
  picked up two extra words, removed during draft review. After tuning
  pause detection, two development trials and one installed build
  trial through the Mac speakers and microphone transcribed the same
  11 words exactly within 0.85 to 1.02 seconds of speech ending.
  Two other installed trials needed cancellation. A diagnostic run
  showed silence throughout and the Mac reported a locked screen.
  These trials used a synthesized voice in one room.
- A controlled Voice chat replay reproduced a word from the previous
  answer when recording started 50 ms after playback, and a faint
  sentence before a delayed reply. Both appeared in the old drafts.
  With the [reply filter](../integration/flow_voice_chat.rs), the same
  local English model returned just the nine intended words in both
  cases and in a quick reply. A separate, louder voice **after** the
  microphone opened was still transcribed. The filter cannot identify
  the speaker. The original incident had no recording to compare.
- Disposable chat tests cover deleting a local transcript, removing a
  Codex link without deleting its session, stale selections, duplicate
  titles and deletion when the CLI is unavailable.
- In the installed signed app, a fresh Codex conversation about this
  checkout showed one completed command at 8 seconds, four at 28 seconds,
  and twelve at 86 seconds. The answer header showed 1 minute 55 seconds
  and 13 actions. The count matched 13 successful command completions.
  This was one live run. The other five providers used fixtures.
- A disposable Codex fixture delivered the expected answer after 186
  seconds with activity every 62 seconds. In a separate trial, the signed
  helper ran real Codex against a temporary Git project. Ask reported a
  command and returned the expected answer from the README in nine seconds.
  The other five CLIs were tested with fixtures only for this change.
- The signed disposable desktop imported synthetic speech with the
  automatic routing Lab enabled. Its Markdown export contained the fixture
  summary and writer. Switching to the Kiro CLI fixture in General changed
  the Jira button and the executable that answered. Local Jira and the
  saved custom prompt still worked. No ticket was posted.
- The installed helper received a real Codex Jira preview for a synthetic
  issue. The other five accounts, live provider-backed meeting notes,
  automatic dictation rewrites and non-Codex live planning remain unverified.
  The installed CLI versions and account settings affect tool access and
  retention. Structured jobs use Kimi ACP plan mode and do not support
  alternate Codex endpoints. Native session resume and reviewed images
  remain Codex-only.
- [Grill me](../integration/grill-me.patch) starts off on each Mac. Tests
  covered the six Ask adapters, including Kimi's default session mode,
  and reopening both old and current Codex messages. The signed helper
  ran a real Codex interview in a temporary Git project. The first
  question, reply, revision and Wrap up took 19.5, 7.8, 10.0 and 16.0
  seconds respectively. All four turns reopened in one thread. The plan
  included the revised decision. No project files changed in those turns.
- With the default profile in that disposable project, Codex declined
  a subsequent file edit. In a second disposable project with Codex
  configured for workspace writes, the same signed helper created the
  requested files in ordinary Ask and Grill me. Both contents matched.
  Neither run changed the user's permissions. The other five CLIs used
  fixtures for these checks.
- In a separate Grill me voice trial, the native Ask view and signed
  helper used a Kiro fixture. macOS synthesized the question and
  recommendation into an audio buffer. The local model transcribed a
  synthetic follow-up into an unsent draft. Revisit and Wrap up survived
  reopening the chat with the microphone off. This trial did not test
  the physical speakers and microphone.
- A separate seven-turn Grill me interview used real Codex, the installed
  app and the MacBook Pro speakers and microphone. None of four synthesized
  replies gained words after playback. Three matched word for word, including
  a reply after 4.5 seconds. The first draft heard “Keep” as “Eat” and was
  corrected before Send. Four repeats of that phrase at two delays, with
  and without the filter, matched. Revisit changed the order in the spoken
  plan. Wrap up left the mic off. Reopening restored the revised plan.
- In the first-word investigation, removing 55 or 90 ms from a synthesized
  “Keep” reproduced “Eat” with both capture modes. The original audio was
  unavailable. On a MacBook Pro, the old Listening cue preceded the first
  level by 61–90 ms. A startup spike could precede digital silence. Voice
  chat now waits for three consecutive levels above −80 dBFS or a second
  of incoming frames. Capture and pause detection start immediately.
  The reply filter preserves quiet openings and gives the recognizer
  300 ms of context without reusing playback.
- On the updated signed app, four fixture replies after Listening kept
  “Keep”. Speech before the cue still produced errors. Six direct Mac
  speaker-to-mic trials matched, three per capture mode. In a real Codex
  interview the original six-word reply was correct on manual Finish
  and again after automatic stop. Two other attempts returned empty
  drafts and one question did not open the mic during the test window.
  Those trials had no audio trace to establish the cause. The tests
  used the built-in microphone and a synthesized reply, without a headset.
- A later replay reproduced an early stop. A 230 ms noise burst started
  the pause timer and Flow finished before the first word. Another
  replay lost the end of a quiet reply. On the updated signed build,
  six replays recovered all six intended words, including the delayed
  reply, a quiet reply and an immediate reply after playback.
- On Mac, Hex's programmatic capture exposes levels and a final result.
  Flow uses the existing meter and the 12 dB speech margin from Hex's
  pause segmenter. The first 1.7 seconds of input cannot auto-finish.
  The usual pause is 850 ms. Faint speech alone gets 3.4 seconds for a
  clearer reply. Loud background sounds can still trigger a pause.
  The staged voice-pause request checks a copy of the unchecked samples
  while recording continues. A blank result keeps the same mic and level
  stream. The next check includes up to 450 ms of overlap, preserving the
  onset of a quick reply. A turn allows 15 seconds of quiet and up to 90
  seconds of recording. Explicit Finish and Cancel are terminal.
- Hands-free conversation requires both a local Lab and an explicit start
  in Ask. The staged adapter uses the bundled macOS voice-processing bridge
  and a separate stream of the existing Silero detector. It retains up to
  half a second of onset audio, pauses playback on sustained speech and
  sends mono PCM to the authenticated local streams service. Speech during
  transcription is buffered. The preview sends recognized words through
  the chat's normal CLI path unless cancelled or extended. Standard Voice
  chat still waits for Send. No upstream snapshot files are changed.
- On the test Mac, enabling VoiceProcessingIO made bus 0 the speaker and
  bus 1 the mic. Rebuilding the nine-channel tap format from a channel
  count failed. Keeping the native planar Float32 layout delivered 22,050
  frames at 44.1 kHz in a half-second check. An immediate cancellation
  produced no late callbacks.
- Synthesized “Pause reading”, “Continue”, “Repeat the last sentence” and
  “Stop reading” invoked local commands in a replay through the installed
  speech model. A single “Pause” was once heard as “Cause”. Requests about
  lines remained ordinary drafts. After two noise bursts, a replay captured
  all six words of the reply starting with “Keep”.
- The installed app replayed a real Codex answer without adding numbers.
  The built-in mic delivered frames while the system output carried the
  answer. Pause closed the mic, Resume reopened it, and Repeat kept it
  active. An uninterrupted replay switched to Listening automatically.
  Finishing a silent take left Send disabled. The built-in speakers were
  muted, so human interruption and acoustic echo rejection remain unverified.
- With automatic follow-ups, the installed app received a fresh Codex
  response in 21 seconds. The built-in mic was active during read-aloud,
  system audio contained the answer and the mic stayed open for a reply.
  Silence ended the session after 15 seconds with no extra turn or draft.
- In a separate controlled replay, synthesized audio scored by the local
  Silero model drove the desktop conversation logic and installed speech
  service. A question during playback paused speech on the fourth positive
  32 ms frame. Real Codex recalled the same color both during the
  interruption and on a third turn after playback. Both follow-ups sent
  automatically. This measures detector timing on a fixture, not the
  latency of a person speaking in the room. Six CLI fixtures also checked
  interrupted turns and chat continuity.
- In an installed Grill me interview with real Codex, four questions
  opened the mic after playback. Finishing a silent take kept the same
  question, disabled Send and offered the mic again. A second empty take
  during the delay before speaking also stayed recoverable. The next
  attempt captured the intended reply. After the final meter adjustment
  and relaunch, the same chat retained its three decisions. The next
  answer led to a fifth automatic mic opening and all six words starting
  with “Keep” matched. Replies used synthesized speech through the Mac
  speakers and built-in mic. No headset or human speaker was tested.
- For noise recovery, the previous helper ended the turn after the first
  noise burst with an empty result. With the same audio, both an opening
  question and a playback follow-up recovered from two bursts and captured
  all six words. On question six of the installed Codex interview, a noise
  burst through the Mac speakers triggered transcription. The mic reopened
  automatically and the next draft contained exactly the six spoken words.
  The draft was cleared without sending.
- [The CLI routing Lab](../integration/cli-routes.patch) is local and
  starts off. Enabling it changes the destination of enabled AI mode
  rewrites, spoken rewrites and provider-backed meeting notes. Turning it
  off restores the built-in OpenCode path. Off and On this Mac never opt
  into a CLI. Direct OpenCode sessions keep their own protocol.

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
2. Open **Ask** from the sidebar. Choose a trusted checkout, use the mic
   to dictate a question about a real file and check the draft. Send and
   check the CLI, elapsed time and activity. For a longer question, check
   that successful actions stay visible between stages. Cancel and check
   that the draft stays and the next question starts with fresh counts.
   After a failed request, check that editing the draft removes Retry.
   Send again, ask a follow-up in a saved Codex chat,
   close and reopen the window. Open **Conversations**, choose the thread and check both turns.
   Choose a second repo and check that the original thread disappears.
3. Open **Computer Use → Start on desktop**. Check that the floating
   control appears and Stop ends the session. Choose **Task tools → Reviewed
   task editor → Open practice window**. Enter “Click Blue, then click Green.”
   Reject once, then approve the plan and check the count and order. Repeat
   with **Approve each action**. Pause and replan, show controls, test a watch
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
   Glass HUD**, **Classic indicator** and **Notch indicator** off, hold the
   shortcut. Hover over the default recording bar and click Pin next to Lock.
   Release and verify the first phrase. Switch to another app and dictate
   again. Confirm both phrases reached the same field once. Unpin and repeat
   with Liquid Glass on. With **Return to app** on, ordinary dictation
   should bring the starting app forward. Pin should
   write to the chosen field with the other app still in front.
   Hover over Pin. Check that the app and original window appear. Close
   that document. Check that the next phrase never goes to the other app.
   With a hidden, classic or notch indicator, repeat the delivery check
   using **Pin dictation to this field** in the menu bar.
   If History is enabled, check the retained text. Verify the field before
   using **Paste last** to avoid duplicates. Check browser navigation with
   `desktop/tests/pin-chat.sh` in a disposable Chrome profile. This opt-in
   test uses local HTML, switches apps and does not open a real account.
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
11. Turn on **Labs → Compact sidebar**. Hover over **Ask** and
    **Computer Use** below Search, then **Labs** and
    **What's new** at the bottom. Verify that all four icons have distinct
    colors at rest in light and dark mode. Hover to check the descriptions,
    shortcuts and installed version. Check each name with VoiceOver. Verify
    ⌘1 opens Ask and ⌘2 opens Computer Use. Shorten the window and scroll
    the sidebar. Both bottom icons should stay beside the Flow Voice
    version shown in Finder’s **Get Info**. Check the credits and Hex
    source link inside Labs and What's new. Turn off the Lab and check the
    original rows return. Repeat with **New settings window** enabled.
12. Choose an app mode with **Casual** and leave **Default** on Polished.
    Dictate in both a matching and an unmatched editor. Choose **Use
    default** in the mode and repeat. Check the mode survives a restart.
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
16. Check **Home** after onboarding and after a relaunch with retained
    History. Check local previews, search, the configured shortcut and
    time saved. In a disposable profile clear History, relaunch and confirm
    lifetime totals remain. Check History off pauses counting. Enable Voice
    accuracy in Labs, choose **Start reading test**, save, reopen and check the previous reading.
    Verify the samples do not appear in History or add to Home usage.
    Test two profiles, offline contributions and a repeated sync.
17. Test both [Annotate destinations](annotate-routing.md) with synthetic
    material. Confirm the selected project and thread before sending.
    A live provider test requires a dedicated test conversation.
18. With **Continuous dictation** off, confirm double-tap inserts once at Stop.
    Turn it on in Labs and double-tap in an empty scratch field. Pause between
    two thoughts, then stop partway through a third. Look for a preview on a
    streaming model, one copy of each thought, one History entry and no Return.
    Repeat with Cancel, an edited draft and a moved caret. Check the unconfirmed
    words before trying Paste last. Compare Pin with Return to app across two
    windows. A pin writes without pulling focus. An unpinned session can return
    to the starting app once at Stop. Verify a hold, Toggle and a whole-message
    transformation separately. Leave a test capture silent for two minutes
    to check the idle limit.
19. Enable **Grill me** under **Labs → Output**. In a disposable project,
    start an interview in Ask with the selected CLI. For a local chat,
    opt in to saving first. Start Voice chat and confirm the recommendation
    plays before the microphone opens. Check that both choices and speech
    wait for Send. Revisit an earlier answer, switch chats and return.
    Send the revision and verify later decisions reopen. Send **Wrap up**
    and confirm the plan leaves the mic off. Reopen the conversation,
    then turn the Lab off and check that the history remains readable.
20. Enable **Hands-free conversation** and explicitly start hands-free
    in a disposable Ask chat. Interrupt an answer without a command, add
    a phrase during the preview and confirm one follow-up in the same
    conversation. Try Esc, then switching windows. Both should preserve
    a pending draft and stop automatic delivery. Check a typed draft and
    standard Voice chat still wait for Send. For the local detector checks
    run `integration/test.sh` with `FLOW_TEST_VAD=1` and `HEX_VAD_MODEL`
    pointing at the installed Silero GGUF.

For a local replay without a microphone, run `integration/test.sh` with
`FLOW_TEST_CONTINUOUS=1`, `HEX_STREAM_MODEL` pointing at the Unified English
GGUF and `HEX_STREAM_WAV` pointing at a synthetic 16 kHz mono PCM16 sentence.
The test sends two copies through the local model, with a pause after each,
and checks insertion before Stop against an in-memory editor. The separate
`desktop/tests/pin-chat.sh` checks native and Chrome fields using disposable
windows. It takes keyboard focus.

## Evidence on Apple silicon

- Continuous dictation passed a synthetic two-phrase replay through the
  local Unified English model. Both phrases reached a test editor before
  Stop and no phrase was repeated. Separate tests covered a single History
  write, deferral until Stop, cancellation and native and Chrome editor
  guards. The signed app exposed the switch, initially off, in a disposable
  profile. A physical double-tap with live speech in a real chat and a
  two-Mac counter comparison remain unverified.
- The signed desktop passed a disposable pane run with synthetic speech.
  The reading test ran from Labs, restored its previous result on reopening
  and left History and usage empty. Selecting Notes updated Dictation style.
  Advanced revealed the Output setup action. The same Jira card produced
  a local preview and a Codex draft through a fixture provider. No issue
  was submitted. The [Writing styles](flow-writing-preview.png),
  [Output](flow-output-preview.png), [Transforms](flow-transforms-preview.png)
  and [Home](flow-home-preview.png) renders use synthetic data.
- A linked installation imported one pair of counters. The signed app
  showed the imported count after a Drive exchange and again after a new
  successful manual sync. Comparing the private ledger before and after
  showed one baseline with unchanged local and daily usage. Home showed
  the same combined count after relaunch. Fresh-device recovery was
  tested using simulated Drive on three local profiles.

- In a disposable signed app, **Compact sidebar** started off. The app
  remembered both choices across relaunches. With the Lab on, all four
  icons opened their panes in the same window in both settings layouts.
  With it off, the full rows returned. The staged tests exercised the
  accessibility names, keyboard selection, search and footer placement.
  Pointer tests checked descriptions and shortcuts in both layouts,
  including the version and the available update action. Fixture renders
  confirmed the default colors in light and dark mode.
  VoiceOver speech remains unverified.
- With **Return to app** on, the initial AppKit request failed to bring
  the starting Practice process forward. Flow withheld the paste.
  A bounded Accessibility request brought that process forward and the
  synthetic dictation landed there. Pin wrote into the starting field
  while the second Practice process kept focus. Unpin before stop restored
  ordinary routing. Unpin after stop invalidated the frozen field.
- The staged Home tests covered day grouping, time saved, privacy disclosure,
  the History handoff and turning Voice accuracy on and off. A signed upgrade
  fixture started with History off. Enabling it imported retained rows and
  older daily totals once, excluded a known cancellation and preserved the
  counts through clearing History and relaunching. The earlier Home version
  used retained History alone.
- The earlier signed test app completed the five-sentence Voice accuracy flow with
  a synthetic audio fixture. Home updated its score. The test did not add
  History entries or dictation counts. Both the ordinary and pinned Practice
  dictations then contributed their final word counts and durations exactly
  once. Testing a person's own speech remains separate.
- The unfocused Chrome fixture reproduced a successful selected-text write
  with no change in the composer. Flow checks the value after writing.
  A fresh Chrome process also needed a role query to expose the editor.
  This follows [Chromium’s application accessibility implementation](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/chrome/browser/chrome_browser_application_mac.mm#395).
- A native text view received two turns while a second app kept focus.
  The [Chrome fixture](../desktop/tests/pin-chat.sh) reproduced a false
  warning when the background editor dropped a trailing space. With the
  fix, all four turns reached the original composer once, including one
  while another Chrome window had focus. The second editor stayed untouched.
  The pin refused both an in-page chat switch and a full navigation.
- An earlier unsent guest ChatGPT web draft retained both phrases after
  switching apps. A tester reported that the text arrived in a Codex chat
  despite the warning. The exact cause in that client and a retest of the
  fixed build there remain open.
- The editor and floating picker tests covered provider choice, an
  unavailable OpenCode service, a stale capture path and visual layout.
  The native bridge staged a single review draft and refused to replace it.
  The helper used a fixture Codex executable to verify the selected thread
  and temporary-file cleanup. Live delivery to a provider remains open.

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
- [Profile photo tests](../desktop/tests/SettingsBackupTest.swift) checked
  the account fields, separate thumbnail request, credential isolation,
  allowed hosts, image types and size limit with simulated responses.
  [Local cache tests](../desktop/tests/GoogleAvatarTest.swift) checked
  cropping, pixel order, offline reuse, switching accounts and sign-out
  during a download. These checks use synthetic images.
  The signed desktop also resumed a linked Google account, completed
  a live sync and displayed the account's thumbnail in the header.
  The normalized 84 × 84 local copy had owner-only read and write access.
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
needs an account check through the account control beside the bell.

For a three-profile sync run, use `desktop/tests/live-sync.sh`. This uses
three disposable engine profiles and replaces only Drive transport in the
sync coordinator. No account, grant or personal audio is required.

For Home migration and retention, run `desktop/tests/live-home.sh`.
For the native pane checks, run `FLOW_TEST_PANES=1 desktop/tests/live-engine.sh`.
Add `FLOW_TEST_ACCURACY=1` to the pane run to exercise the reading test with
synthetic speech. The fixture repeats the same clip for every prompt, so
the resulting score has no significance for recognition quality.
The opt-in test uses macOS Accessibility and English labels. It checks window
identity, the two credits, a Jira preview, prompt and Scratchpad files
and the Google sheet in a disposable profile. To exercise the recording
bar too, run `FLOW_TEST_PANES=1 FLOW_TEST_BAR=1 desktop/tests/live-engine.sh`.
That test brings Practice to the front and moves the pointer to the default
HUD with Liquid Glass off. It checks Pin’s hover plate and accessible destination, switches focus
to a second Practice instance, then verifies only the first received text.
The staged tests in `integration/test.sh` cover hover controls with Liquid
Glass both off and on.

Run `desktop/tests/live-tasks.sh` on an unlocked Mac. This offline check
uses only disposable Practice windows. It tests pinned field delivery,
checks both increment buttons and their linked counters, then submits
two presses through the Swift task model and signed helpers. It expects
one plan review, two verified steps and independent confirmation of the
order. Set `CARGO_TARGET_DIR="$HOME/Applications"` to check the installed
bundle. The test uses a temporary profile and never uses a provider.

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
"$FLOW_ENGINE_PATH" quit
```

For each update, repeat both input paths, failure and cancellation tests,
the per-repository and target checks above and the upstream suites. Compare
permission prompts, device selection, latency, memory, meeting retention,
Labs availability and rollback using a copy of the previous profile. Record
untested hardware and regressions explicitly.
