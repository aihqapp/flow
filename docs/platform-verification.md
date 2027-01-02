# Native platform verification

Development evidence for [#15](https://github.com/aihqapp/flow/issues/15),
1 January 2027. No platform is cleared for distribution. See [PR
checks](https://github.com/aihqapp/flow/pull/16/checks) for revision-specific
build results. Cancelled jobs give no pass. [Earlier Mac trials](compatibility.md)
and the [floating session](skydive.md#current-checkpoint) remain separate.

PASS covers only the named exercise. FAIL includes missing implementations.
BLOCKED needs a resource or authorization. NOT TESTED makes no claim.

### Windows 0.1.33 workspace

After onboarding, a normal Windows launch opens Home. A hidden launch
keeps the voice host in the tray. Ctrl+K filters workspace screens.
Choose a theme or compact navigation at the bottom of the sidebar.
The theme applies on the next workspace launch. General, Output, History,
Meetings, Labs and What's new appear inside the workspace. The bundled
voice process still owns those controls. The sidebar stays available and
the host validates the requested pane before opening it. Google sync runs while the workspace stays open.

Scratchpad holds up to five temporary drafts in memory. Closing the window
discards them after confirmation. Transforms previews four formats locally.
AI previews require review and an explicit send to the named provider.
Writing styles uses the existing settings bridge for global styles and
opens native rules for app-specific editing. The native modes editor
requires its Lab. Embedded settings follow the workspace theme. The standalone host
keeps its own appearance preference.

Run `pwsh -NoProfile -STA -File scripts/windows-shell-smoke.ps1 <layout>`
for isolated light and dark navigation, draft retention, transform results
and account isolation. Also run the workspace and desktop fixtures. A
visible route alone does not verify a permission or a completed edit.

On an interactive Windows desktop, run
`pwsh -NoProfile -STA -File scripts/windows-navigation-smoke.ps1 <expanded-layout>`
with a separate build. It creates an isolated voice profile using fixture audio,
opens Home through the host, sends a sample preview to Transforms, verifies
four style changes through settings readback and checks the return to the
same workspace from six native screens. Version 0.1.32 displays Windows
key names for portable shortcuts. The bindings themselves are unchanged.

For a disposable Windows session, start Calculator closed and use "Open
Calculator and compute 125 times 8 then clear calculator then open Notes".
Check the result, cleared display, selected new blank tab and preservation
of restored tabs. Repeat after exiting Notepad with synthetic saved tabs.
Run `scripts/windows-notes-offline.ps1 <layout>/FlowWorkspace.exe` to test
the tab identity checks independently. A new window in a running Notepad
session does not establish a cold process start.

### Windows 0.1.30 additions

In the floating Windows apps conversation try “Open Calculator and compute
125 times 8”, “clear calc values”, “Open Notes”, “Maximize Notes”, “Where
do I create a new note?”, “Click it” and “What was done?”. Notes opens
Microsoft Notepad. Use disposable windows in Standard mode and a tabbed
Notepad. The [checkpoint](skydive.md#current-checkpoint) records the observed
session. Run `scripts/windows-calculator-smoke.ps1` for offline parsing.
With a disposable Calculator, use `-Live` and switch to it when prompted.
With a single blank Notepad tab in front, run Windows PowerShell in STA
mode with `scripts/windows-notes-smoke.ps1 -Layout <layout> -DisposableNotepad`.
It leaves a second blank tab.

**Dictation recovery** is an opt-in, local Windows Lab, off by default.
The Windows stage reuses the recovery logic from PR #17. For short ordinary
Parakeet Unified English dictations (up to 15 seconds), it can retry quiet
or empty speech. Automatic Send, printed output and separate service capture
paths are excluded. Recovered words can be incomplete. The original clip
is kept under the normal history policy. Only the retry decode is local.
Recovered text follows the chosen output processing, including any external
transforms. The switch stays on this device.
In a disposable Windows profile, a fixture at 0.4% original amplitude
left an empty editor with the Lab off and inserted the expected word once
with it on. At 1.2% both paths inserted it once. Physical room noise and
microphone behavior remain unverified.

The 0.1.20 x64 development host passed startup and direct transcription
but overflowed the main thread stack on automatic Ask capture (0xC00000FD).
With the staged MSVC stack reserve raised to 8 MiB, the same offline WAV
passed both initial capture and the after-playback follow-up. Packaging
checks the linked executable's reserve. Physical input remains a separate test.

| Exercise | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Locked helper tests and release build | PASS x64 and ARM64 | PASS | PASS x64 |
| Host build and package | PASS x64 development MSIX | PASS development app | PASS amd64 Debian |
| Complete integrated desktop like macOS | FAIL | PASS build only | FAIL |
| Interactive launch | PASS extracted payload | BLOCKED native session | BLOCKED native session |
| Transcription and one paste per request | PASS synthetic speech | NOT TESTED | NOT TESTED |
| Double tap, locked stop and optional Escape cancellation | PASS | NOT TESTED | NOT TESTED |
| Physical hold, pauses, continuous speech and mic selection | NOT TESTED | NOT TESTED | NOT TESTED |
| Mic denial, hot unplug and reconnect | NOT TESTED | NOT TESTED | NOT TESTED |
| Dictation history, tray, notifications, login and themes | NOT TESTED | NOT TESTED | NOT TESTED |
| Settings after payload swap and forced process exit | PASS | NOT TESTED | NOT TESTED |
| Ask protocol, history and cancellation fixtures | PASS | PASS | PASS |
| Ask workspace, named conversation, restart, cancellation, synthetic voice and playback controls | PASS x64 fixture | NOT TESTED | FAIL |
| Selectable formatted Ask answers, tables, code, streaming and passage highlighting | PASS x64 fixtures | NOT TESTED | NOT TESTED |
| Selected image preview, cancellation and reply with disposable CLI | PASS x64 | NOT TESTED | NOT TESTED |
| Multi-window control listing, maximize, restore and focus | PASS x64 WinForms and WPF | NOT TESTED | NOT TESTED |
| Google callback validation and v2 preference merge | PASS synthetic and live read-only | NOT TESTED | NOT TESTED |
| Selected read-only window OCR and text location | PASS x64 painted text | NOT TESTED | NOT TESTED |
| Reviewed UI Automation field transfer between selected apps, stale field and delayed Stop | PASS x64 WinForms | NOT TESTED | NOT TESTED |
| Complete formatting, interview with live provider and voice interruption | FAIL | NOT TESTED | FAIL |
| Reviewed browser and native button through installed workspace | PASS x64 fixtures | NOT TESTED | FAIL |
| Complete floating conversation and general app actions | FAIL | NOT TESTED | FAIL |
| Live Codex synthetic visual recognition and planning | PASS x64 | NOT TESTED | NOT TESTED |
| Live Drive v2 round trip and AI preview | PASS synthetic profiles and text | BLOCKED opt-in | BLOCKED opt-in |
| Home and usage workspace UI | PASS local and synced totals | NOT TESTED | FAIL |
| Reviewed native button, stale approval and sensitive targets | PASS limited Win32 fixture | NOT TESTED | FAIL no controller |
| Browser helper with disposable local pages | PASS visible Chromium | NOT TESTED | NOT TESTED |
| Open-ended autonomous workflows, general keyboard and mouse actions and cross-app floating follow-ups | FAIL | NOT TESTED | FAIL |
| Global Computer Use stop registration, conflict and cancellation message | PASS x64 fixture | NOT TESTED | NOT TESTED |
| Private storage and process cleanup tests | PASS | PASS | PASS |
| OS credential store and permission prompts | NOT TESTED | NOT TESTED | NOT TESTED |
| Network interruption during real session | NOT TESTED | NOT TESTED | NOT TESTED |
| Signed install, upgrade, permission retention and removal | BLOCKED signing | BLOCKED signing | NOT TESTED |
| Performance and stability qualification | NOT TESTED long duration | NOT TESTED | NOT TESTED |

[Hosted evidence at e47864d](https://github.com/aihqapp/flow/actions/runs/53108151573)
includes 376 passing staged Mac integration tests and a built Mac app.
The Mac acceptance rerun failed its progress timing case. Ubuntu installed
an older synthetic revision, upgraded to 0.1.0, checked a profile marker,
rendered a fixture with Xvfb and purged the package. Windows signed and
registered a test MSIX but its installed CLI failed. Check the current
revision separately. The native writer fixture retains the same deadlines.
Windows now checks for Media Foundation before starting video work.

Windows and Linux stage the pinned Rune dictation UI with adjacent Flow
helpers. Windows adds a bundled WPF workspace. The Swift/AppKit interface remains
Mac-specific. Windows uses Job Objects, local pipes, ACLs and Win32 controls.
Unix retains process groups and Unix file identities. Linux has no hardware
takeover signal in the shared controller. Do not rely on unattended input. Windows x64 uses
Vulkan, Windows ARM64 uses CPU decoding. Linux input depends on the compositor,
portal and clipboard support. The unified product has no computer-plans flag.

## Windows 0.1.28

Ask and Computer Use can interrupt spoken replies when the user enables
Hands-free. For Computer Use select Read aloud as well. The microphone
meter pauses speech on sustained sound. Keep speaking briefly while
playback is paused. Flow checks for sound continuing after the pause,
discards the interruption and listens for a new instruction after quiet.
If sound disappears, Flow treats it as possible echo, adjusts the onset
threshold for that reply and resumes. Stop, opt-out or type to cancel.
Manual Read last and ordinary Voice chat do not arm this meter.
This is an acoustic heuristic. Loud background noise can interrupt it.
Testing with physical speakers and headphones remains necessary.

For an isolated host with a synthetic WAV, run
`scripts/windows-playback-smoke.ps1 -Layout LAYOUT -HostPid PID -Case interrupt`
in Windows PowerShell. The test speaks an audible phrase. Use 16 kHz mono
PCM with 1.3 seconds of leading silence, sustained speech, then at least
six seconds of silence. Use a 230 ms pulse for echo and silent input for
quiet, pause and cancel. No real provider is required. Never use a personal
profile or microphone for these fixtures.

In the floating Windows apps pane, try “Inspect the controls in
FixtureDraft, switch to FixtureMessage and inspect its controls, then
return to FixtureDraft.” This runs locally without prior pinning when the
eligible apps are unique. The new name resolution covers focus, control
listing, maximize and restore. It does not grant access to field values,
authorize transfers or permit arbitrary provider commands.

## Windows 0.1.27

With Hands-free enabled, speak to interrupt an active floating Windows
apps workflow. The meter discards the interruption. Pause until Flow
shows Listening, then speak a fresh instruction. The meter requires
600 ms of continuous quiet and a successful capture release. Loss of
permission, microphone or session, physical takeover and a typed draft
must not restart recording. Stop or uncheck Hands-free to disarm it.
During reply playback use Talk instead. This is not echo cancellation.

PASS generated audio during a disposable two-window focus sequence.
The workspace stopped switching, automatically listened and recognized
“Pause listening”. Typing, Stop and unchecking prevented a pending restart
in separate runs. Physical room noise and headset behavior are NOT TESTED.
Try “Actually, return to app FixtureMessage then list controls in it”
after switching between the generated apps. An ambiguous reference needs
clarification. Home and Google sync behavior are unchanged.

## Windows 0.1.26

The local Home preview checks retention, cancellation and sensitive content
before admitting up to five excerpts per day for four days with eligible
entries. Search covers these previews only. They are not sync records.
The filter is heuristic. Disable History to keep dictated text out of Home.

The floating Windows apps pane accepts a sequence of named switches,
contextual inspection and a return to the prior verified window. Ambiguous
targets need clarification. With Hands-free enabled, direct workflows
wait for the microphone meter before starting. Sustained sound can stop
a workflow even when it is not speech. This mode discards the interruption
audio. Type a correction or choose Talk. Use the visible interruption
control during playback. Open-speaker voice interruption is NOT TESTED.

PASS synthetic Windows cross-app work and separate live text and image
fixtures. For the latter run `powershell -NoProfile -STA -File
scripts/windows-desktop-smoke.ps1 -Layout LAYOUT -LiveCodexBoard`
only with permission to use quota and share the generated board. The
fixture checks the selected process, controls and local OCR before sharing.
This is a reviewed image plan. It does not establish autonomous operation
on arbitrary desktops or in unsupported apps.

## Windows 0.1.25

PASS contention recovery on an active, previously authorized connection.
For regression testing, use a disposable Windows account and keep the
Google sync tab in view. After the first successful sync, have a second
process hold the workspace's per-user sync mutex for 20 seconds. Confirm
that the tab reports a retry while still offering **Pause sync**. Release
the mutex and verify a new remote check within the next polling cycle with
no additional consent, edits or duplicated records. This retry only handles
an unavailable mutex before exchange begins. Invalid grants still stop sync.

PASS private capture with disposable WAV input on 0.1.23, including manual
stop, 30-second automatic stop, all five sentences, final score display and
cancel during a new recording. The host returned to idle with zero usage.

## Windows 0.1.23

The per-user upgrade retained the encrypted settings and sync checkpoint.
The workspace resumed sync, and Home displayed local usage and the last
account totals separately. The standalone controls test passed on an
interactive desktop with the foreground guard in place. When Windows
withholds focus, activate the fixture title bar before the test timeout.

Run `scripts/windows-home-smoke.ps1 LAYOUT` in Windows PowerShell STA for
daily rollover, saved time and the five-sentence accuracy score. The schema
test checks latest-score selection and retry without a second contribution.
Physical speech and live Mac-to-Windows convergence need separate acceptance.

## Reproduce

Run the [development checks](../README.md#development), then
`cargo +stable build --locked --release --bins` and
`python scripts/helper-smoke.py target/release`. With Python 3.12 or newer,
`python integration/native.py target/voice` needs a fresh destination.
It verifies the Git archive before applying Flow changes to staging.
The clean export contained 1,953 files including 165 WAVs. Never launch
the intermediate host under the upstream name.

See [Check](../.github/workflows/check.yml) for dependencies, SDK checksum,
environment and package commands. Use native MSVC, CMake and Ninja on Windows.
The MSIX combines a debug host with release helpers. Ubuntu checks a
synthetic package revision upgrade and a headless render. Both packages
are for validation only. Use `desktop/build.sh` and
`desktop/tests/rebuild.sh` on macOS.

## Windows workspace · 0.1.17 development build

The Windows browser checks readiness with a private protocol version
request before applying the download policy. A cold browser has 15 seconds
to establish that connection. Subsequent commands retain their five-second
limit and any shorter task deadline. No failed command is replayed.

**Computer Use → Windows apps** uses the reviewed editor. Choose
**Add window**, then bring the desired app to the foreground within ten
seconds. Hold it there until selected. Return to Flow, repeat for the next
app and check the window numbers. Each inspection shows the target title.
Review the selected window, field and proposed value before approving.
Keep the mouse and keyboard still during dispatch. Stop clears the list.

- Windows uses the signed-in Codex CLI by default. Codex resolves its own
  session without a temporary authentication link. Flow runs ephemeral
  read-only requests in a disposable directory with user config, rules,
  hooks, plugins and memory disabled. **Codex account** optionally selects
  a separate account for these tasks.
  This uses a private Codex home and the operating system keyring. The
  normal Ask account remains separate. Sign out in the same menu to
  restore the original authentication path. Test this boundary with
  `pwsh -NoProfile -File scripts/windows-login-smoke.ps1 LAYOUT`.
- **Ask about image** previews one still of the selected read-only app.
  Inspect it for sensitive information. Sharing sends the reviewed image
  and question to the selected Codex CLI in an isolated session. Responses
  are text only. **Plan from image** shares one separately reviewed still
  for planning. Inspect the proposed operations before running them.
  A synthetic two-shape image passed live recognition and label-based
  planning. This does not establish general accuracy on arbitrary desktops.
  For an opt-in live text workflow run `scripts/windows-desktop-smoke.ps1
  LAYOUT -WpfDestination -LiveCodexWorkflow`. It uses provider quota and
  stops before any image cases. Run the default fixture separately.
  Use `pwsh -File scripts/windows-live-visual.ps1 -Layout LAYOUT -Live`
  for two quota-consuming checks with a generated image only.
- Type `List controls in 1 then maximize 2 then restore 2 then focus 1`.
  The editor reviews the whole sequence. Floating local sequences run
  directly. A final field replacement has separate confirmation. Use
  `What did you do?` to recall completed steps. Stop clears that context.
  **Plan with AI** can translate an instruction using Codex after consent.
  It receives no screenshots, control values or window titles from Flow.
  Plans can contain up to 32 operations across eight windows. In the
  floating interface try `Switch to app Notepad` with a single visible
  eligible Notepad window. Then try `List controls in it` or
  `Do the same in the other window` with two windows. `Find control Draft
  across windows` checks the selected windows and confirms a unique match.
  Automatic provider-proposed focus and resize sequences must match the
  complete positive instruction in order, count, operation and target.
  Other proposals need review. Field replacement has separate consent.
  Unsupported or stale steps halt execution. Windows can deny a foreground
  change. No focus rights or input events are synthesized by the app.
- **Read window** uses offline Windows OCR on the selected read-only client
  area. Try `Where is Notebook?` for the location of a matching line.
  A Windows OCR language pack is required. This is text recognition, not
  general scene interpretation. No coordinates are used to inject input.
- **Show controls** lists eligible UI Automation controls. Try `Toggle Reviewed`,
  `Select Green`, `Click Mark` or `Set Message to Hello`. Set replaces
  the entire field. A button invocation alone does not prove its effect.
- `Copy Draft from 1 to Message in 2` previews the local source snapshot,
  switches to the destination after review and offers one write. No clipboard
  or provider is involved. Review again if the destination form changes.
  Unnamed, duplicate, sensitive, unsupported and elevated targets may be
  unavailable. Sensitive-text detection is heuristic. Use disposable data.
- Ask renders selectable headings, emphasis, lists, tables, quotes and code.
  Links are inert. Large or complex replies fall back to silent plain text.
  Full CommonMark and live spoken highlighting remain unqualified.

Run `scripts/windows-format-smoke.ps1 LAYOUT` and
`scripts/windows-vision-smoke.ps1 LAYOUT` in Windows PowerShell with STA.
Use a non-elevated interactive desktop for the OCR test. Run
`pwsh -STA -File scripts/windows-desktop-smoke.ps1 LAYOUT` and
`pwsh -File scripts/windows-controls-smoke.ps1` separately with no other
focus-changing tests. The last test compiles the adapter directly. The
desktop test exercises the bundled workspace and independently checks the
destination application's change log. Repeat it with `-WpfDestination`
to transfer from WinForms to WPF, toggle a checkbox, select a tab and
expand a combo box. LAYOUT is the installed directory
or unpacked package. The build uses Windows SDK metadata and the .NET
Framework UI Automation assemblies.

For [Google sync](settings-sync.md), open the sidebar or tray entry.
Run `scripts/windows-google-smoke.ps1 LAYOUT` and
`scripts/windows-schema-smoke.ps1 LAYOUT` in Windows PowerShell STA.
The callback and merge checks use synthetic inputs. Run the Rust suite
separately from this desktop automation because it detects manual takeover.
The high-core Windows test suite now schedules at most three simultaneous
synthetic process fixtures in the unit test binary. The worker count,
production timeouts and all in-test deadlines are unchanged.

After onboarding, open **Flow Ask** or **Computer Use** in the sidebar
or tray. Both open the same native workspace. Switching panes stops active
work. Choose a trusted Git checkout in Ask and an installed AI CLI. Enter
a lowercase chat name to save a conversation. A blank name asks once.
Review the project, provider and sharing scope before checking trust.
Voice chat detects pauses and waits for Send on each turn. A named Codex
chat accepts a reviewed, locally edited PNG up to 1 MiB. Attachments
require manual Send and are cleared on project, chat or provider changes. Model
settings affect the selected CLI. Hands-free mode sends after four seconds,
then speaks the reply. Switch windows or cancel to stop. Speak and Finish
let you review text manually. Project path and pin preference use current-user
DPAPI in the registry. Conversation content stays with the existing helper.

Computer Use starts in a disposable browser. AI planning requires a separate
sharing decision. Windows buttons requires a foreground window containing
only standard push buttons. Switch to it within three seconds of sending
and again after approving. **Start on desktop** floats the reviewed editor.
Esc works while that window has focus. Pin keeps it above other windows.
Computer Use hands-free requires separate
consent to auto-submit, including when another window is in front.
Minimizing disarmed the synthetic session and restoring did not rearm it.
A manual recording blocked enabling automatic submission mid-turn.
Typed Finish, spoken Finish and the Finish button disarm automatic
listening before the browser can return a terminal reply.
Test physical lock and reconnect separately. The packaged browser smoke
test covers cancellation before approval, floating readback, pause, resume
and finish with a loopback-only page.
While Computer Use is open, **Ctrl+Shift+F11** stops the current task
from another window on the same desktop. Check the registration indicator.
If another program owns the shortcut, use Stop or focus Flow and press Esc.
Stopping cannot reverse an action already dispatched. The packaged test
checks a conflict and delivers WM_HOTKEY to the hidden owner during floating
review. Verify physical key delivery separately. General desktop automation
remains incomplete. Do not use this build for unattended tasks.

Run `pwsh -NoProfile -File scripts/windows-workspace-smoke.ps1 <expanded-directory>`
on an interactive Windows desktop with Git. It creates its own project,
CLI and private synthetic session under a temporary profile. The packaged
and installed builds both passed trust, saved chat, resume, cancellation
and restart checks. A synthetic WAV through the installed host and local
Parakeet produced the intended sentence in Ask. Short captures wholly
inside the looping fixture's silence returned no words. Automatic capture initially
failed with HTTP 404 because the Windows service lacked the voice-pause
route. The staging patch binds a pause reply to the active owner and
shares the playback boundary and slicing logic with the Mac implementation.
The synthetic first turn and playback follow-up both passed. Hands-free
sent after the countdown, played the reply and listened again until Cancel.
The test provider answered and Windows playback accepted pause, resume and stop. Physical
mic capture, acoustic interruption and a live provider remain unverified.

The installed workspace opened a loopback page after review and returned
its unique heading. Browser follow-up, pause, resume and finish passed.
The Win32 fixture counted exactly one approved press. Missing focus
stopped the first attempt. Two controller tests and 44 desktop and adapter
tests passed. Chromium undo once stopped on an unconfirmed action. It passed
alone and all five browser tests passed on rerun. The cause is unresolved.
Do not retry an unconfirmed effect automatically.

Windows anonymous pipes reported no writable quota during Ask even with
a reader attached. A bounded worker now delivers preview events in order.
The packaged UI test holds the test CLI open until the first preview is
visible, rejects commentary in that preview and checks the saved turn count.
If previews back up, the helper can discard intermediate activity and
stop the speech preview without dropping the validated answer. A saturated
queue retains the latest cumulative activity before finishing. ARM64 CI
exposed stale activity after a burst on the previous implementation.

The unsigned per-user MSI upgraded 0.1.6 through 0.1.10, 0.1.12 and 0.1.13 to 0.1.14. All six application
files matched the expanded package. The onboarding marker and three model
hashes matched, and settings.json remained absent on both sides. A separate
fixture installation preserved a nondefault release-microphone preference
across upgrade from 0.1.7 to 0.1.8 and removal. Repeat with a signed build
before release.

On this 32-thread machine the default parallel suite hit intermittent
controller deadline and child-output timing failures. Fixture construction
now precedes the timed launch checks. No deadline or assertion changed.
Repeat both default concurrency and `cargo +stable test --locked -- --test-threads=4`
on a quiet Windows runner and investigate contention before release.

## Windows observations

- Extracted the unsigned package outside the checkout to a Unicode path
  with spaces. Used disposable data, an isolated browser, empty editors
  and a generated WAV with silence around one sentence. Local Parakeet
  transcribed it. The fixture replaces microphone audio.
- Verified one occurrence in Notepad, Chrome and VS Code. Left Alt twice
  started locked dictation. Another tap stopped it. Escape in Hold mode
  needed the Cancel in any mode Lab. Cancellation then left text unchanged.
- Observed warm first frames at 240 and 269 ms, one finish to transcript
  at 121 ms and one cancellation at 9 ms. A ten-second idle sample used
  0.53 CPU seconds and about 413 MiB resident. Release latency remains open.
- Repeated cancellations accumulated sleeping HUD workers. The staging
  patch coalesces deadlines while preserving GPU retention. In a new
  package, 50 warmup cycles followed by 300 more left one HUD worker,
  884 handles (from 890) and 396 MiB resident. The previous build
  retained about 240 extra handles following 300 cycles. To reproduce,
  launch the extracted host with disposable FLOW_ENGINE_DIR, FLOW_DATA_DIR
  and a synthetic HEX_AUDIO_FIXTURE. With the recording indicator enabled
  and a local model ready, use the same environment to run
  `python scripts/windows-hud-test.py <extracted-flow.exe> <host-pid>`.
  Never point this live check at a personal profile.
- Run `cargo +stable test --locked --test windows_control -- --include-ignored`
  and focus the synthetic fixture. It accepted one reviewed press and
  rejected changed, duplicate and sensitive controls. Only direct standard
  push buttons in a foreground button-only window qualify.

## Windows per-user install

Build the staged host and helpers with the release profile. Run
`scripts/windows-package.ps1` with the staged host and a new destination.
Use the validated expanded directory as input to the MSI builder. Use
the verified WiX 3.14.1 tools from the WiX NuGet package.

```powershell
./scripts/windows-msi.ps1 -Layout target/package/expanded -WixTools target/wix/tools -Destination target/installer -Version 0.1.5
```

The MSI installs the bundled host, both helpers and notices under the
current account's LocalAppData Programs folder. It adds a Start shortcut
and a Windows Installer uninstall entry. It does not change PATH or the
certificate trust store. Use Apps in Settings to remove it. The MSI
preserves profile data. The per-user WiX ICE91 diagnostic is expected.
Use the -Fixture switch for a separate product identity when testing
upgrades. Always point the fixture at disposable engine and data folders.
The MSIX and MSI are alternative development packages. Install only one.

## Mac workstation handoff

Resume from [PR 16](https://github.com/aihqapp/flow/pull/16) in a clean
checkout. Read AGENTS.md and the floating conversation checkpoint before
changing anything. Check the latest head, compare against the protected
base and preserve local settings, permissions and signing identity. Keep
the installed Mac app untouched until the build and identity checks pass
and installation is authorized.

- [Mac build at e47864d](https://github.com/aihqapp/flow/actions/runs/53108151573/job/164456010634)
  built the unified app and reached plan acceptance. Recheck progress
  timing with the new native writer. Run desktop/test.sh, integration/test.sh,
  desktop/build.sh, desktop/tests/rebuild.sh and scripts/plan-acceptance.py.
  Run the paired 1,000-trial benchmark on an idle Mac. Keep real accounts
  opt-in. Resume the live session at the documented unresolved turn.
- [Linux runtime at 811567b](https://github.com/aihqapp/flow/actions/runs/53110025539/job/164461682018)
  returned ETXTBSY while starting the disposable controller in
  ambiguous_or_changed_target_consumes_approval. Earlier Linux tests passed.
  Reproduce on a native Linux runner with repeated parallel tests and
  inspect fixture file descriptor lifetimes. Keep approval assertions.
  [Ubuntu package test](https://github.com/aihqapp/flow/actions/runs/53108151573/job/164456010482)
  passed with SHA-256
  `7f71652f3d16c1880dcf0cd97419d854130d17d7fbcb842d8f356fdd50b3db6a`.
  Rebuild on Ubuntu. No package was published. A Mac session alone cannot
  qualify Linux input, portals or permission recovery.

## Outstanding native gates

1. On fresh Windows x64 and ARM64 VMs sign with a trusted test identity,
   install, launch from Start, change settings, upgrade and remove. Check
   tray, startup, shortcuts, private files and remaining processes.
2. On macOS verify both native jobs, then test signed upgrades, TCC denial
   and recovery, the [live procedure](compatibility.md) and the pending
   Calculator and Notes conversation. Verify distribution trust separately.
3. On Ubuntu exercise clean install and upgrade in X11 and Wayland sessions.
   Check portal consent, focus changes, paste restoration, shortcuts and
   service cleanup after removal. Qualify ARM64 separately.
4. On each OS test physical speech, device loss, offline retries, sustained
   recording and recovery. Complete missing workspace and controller surfaces
   before testing full Ask, sync and supervised Computer Use. Use authorized
   disposable accounts only. Apply the [release gates](release.md).
