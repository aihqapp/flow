# Native platform verification

Development evidence for [#15](https://github.com/aihqapp/flow/issues/15),
1 January 2027. No platform is cleared for distribution. See [PR
checks](https://github.com/aihqapp/flow/pull/16/checks) for revision-specific
build results. Cancelled jobs give no pass. [Earlier Mac trials](compatibility.md)
and the [floating session](skydive.md#current-checkpoint) remain separate.

PASS covers only the named exercise. FAIL includes missing implementations.
BLOCKED needs a resource or authorization. NOT TESTED makes no claim.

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
| Ask workspace, formatted streaming, interviews, Grill me, speech and interruption | FAIL | NOT TESTED | FAIL |
| Live providers, AI transforms and Google sync | BLOCKED opt-in | BLOCKED opt-in | BLOCKED opt-in |
| Home, usage and Google workspace UI | FAIL | NOT TESTED | FAIL |
| Reviewed native button, stale approval and sensitive targets | PASS limited Win32 fixture | NOT TESTED | FAIL no controller |
| Browser helper with disposable local pages | PASS visible Chromium | NOT TESTED | NOT TESTED |
| Screen understanding, general keyboard and mouse actions, floating follow-ups and emergency stop | FAIL | NOT TESTED | FAIL |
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
helpers. The integrated Swift/AppKit Ask and Computer Use experience remains
Mac-specific. Windows uses Job Objects, local pipes, ACLs and Win32 controls.
Unix retains process groups and Unix file identities. Linux has no hardware
takeover signal in the shared controller. Do not rely on unattended input. Windows x64 uses
Vulkan, Windows ARM64 uses CPU decoding. Linux input depends on the compositor,
portal and clipboard support. The unified product has no computer-plans flag.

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
