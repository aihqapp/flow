# Updating the Hex desktop source

[Hex](https://github.com/anomalyco/hex) supplies the desktop engine. The
[lock](source.lock) records the release tag, full Git commit and a SHA-256
digest of the selected tree. The initial import is
[v3.9.1](https://github.com/anomalyco/hex/tree/26e54a836bad1398b825bccd436b67eb573004b5).
Keep this tree byte-for-byte identical to the selected upstream files.
Apply Flow patches to a disposable build copy. Never run builds, formatters
or fixture updates in `upstream/hex`.

The [import script](source.sh) lists the inputs. These include Cargo manifests,
the desktop crates, native helpers, macOS packaging inputs, embedded skills,
resources, tests and their fixtures. Rust tests reference two files from
the site and two Swift files from the mobile app. Those four fixtures are
included. The website, mobile apps, release workflows, SDKs and downloaded
models are outside the snapshot. Preserve the [MIT license](../upstream/hex/LICENSE)
and [third-party notices](../upstream/hex/THIRD_PARTY_NOTICES.md) in the bundle.

[Desktop navigation and wiring](desktop.patch) use [Flow panes](flow_panes.rs)
and [pinned dictation](flow_pin.rs) in the staged tree. Apply
[the recording and writing patch](recording.patch) after branding. Check its
HUD geometry, mode selection and fresh-profile defaults on every adoption.
[Scratchpad](flow_writing.rs) and [prompt previews](flow_prompts.rs) own
their local files. The startup hook in [sync.patch](sync.patch) resumes a linked
account when the desktop launches. Review the [portable schema](../desktop/SettingsSync.swift)
when settings keys, mode fields, permission gates or supported choices change.
Run the [two-profile check](../desktop/tests/live-sync.sh) and
[Mac setup navigation](../desktop/tests/live-setup.sh) with the new bundle.
For a disposable desktop use separate Flow data and engine directories
and launch with `app --hidden --no-shortcuts`. A separate profile alone
still shares global keyboard events. [Shortcut isolation](shortcuts.patch)
also suppresses shortcuts whenever the desktop uses `HEX_AUDIO_FIXTURE`.
Verify the listener and event taps stay suspended through Labs reloads
and menu resume, while explicit local API capture still works. Keep the
normal macOS home for real Google sign-in. Use a separate Keychain service
and disposable Drive records for account tests. Redirecting the system
home can hide the login Keychain. Cancel any reset prompt.

Check the status and settings reports against [MacSetup](../desktop/MacSetup.swift).
A checklist action may only open a known pane or a locally available Lab.
The sheet must never turn on a feature based on a cloud hint.
Keep personal OAuth client configuration out of Git and release artifacts. Keep Flow-owned
credit text outside the brand substitution, including the Hex name,
license and source link. Verify the release's credit against its LICENSE.
During adoption, check the native slot lifecycle, outgoing dictation
policy, per-app Modes editor and History playback against the next release.

[Home](flow_home.rs) reads the existing History store. Apply the
[measurement hook](metrics.patch) to the staged worker after sidebar
integration. Check [the aggregate bridge](flow_metrics.rs) against changes
to History writes, cancellation and the daily Labs ledger. Apply the
[accuracy Lab](accuracy-lab.patch) after the sidebar Lab and check the
service recording path still bypasses History. Recheck first launch,
onboarding, explicit settings links and the history-off state after adopting
a new release. Check the reading action inside the enabled Lab.
Apply [Writing styles](writing-cards.patch) before [Output](output-preview.patch).
Both use the same selected mode. Compare rule selection, website matching,
local step ordering and the skipped-step disclosure with the dictation
pipeline. Keep the one-time import outside each device’s counters.

Pin uses a separate display label for the local window title.
Keep it out of History, logs, provider requests and saved preferences.
Retest both normal and failed delivery, including disabled History and audio.
Apply [provider.patch](provider.patch) and [cli-routes.patch](cli-routes.patch)
after Output. The UI and bundled helper share the [CLI registry](../src/provider.rs).
Check the Modes processor, spoken prompts, meeting generator and model
picker when updating. The automatic routing Lab starts off. Test both
states, including unavailable CLI, local outputs and the policy lock.
Keep session-specific OpenCode actions separate from one-off requests.

Check [Return to app](return-to-app.patch) separately from Pin. The Lab
can request the starting app once through Accessibility when normal activation
doesn't work. Recheck the foreground process at paste time. A pinned field
must never request activation or fall back to an ordinary paste.

Apply [the Continuous dictation Lab](continuous-lab.patch) and its
[capture and delivery hooks](continuous.patch) after the shared header. The [session](flow_continuous.rs)
uses the existing pause detector, speech engine, local corrections and History.
Check the two double-tap transitions, capture sample offsets, stream ownership,
the silence gate and the output worker on every adoption. A requested double-tap
must suppress automatic Return even if processing waits for Stop. Exercise
the [replay and editor checks](../docs/compatibility.md#what-to-test-in-the-app).
If [Hex adopts pause insertion](https://github.com/anomalyco/hex/issues/3884),
compare it with these tests and remove overlapping hooks before enabling it.
Keep Flow's field verification and per-device opt-in.

Apply [Voice chat](voice-chat.patch) after Continuous dictation. Check that
the service passes the helper's capture source through to recognition and
that `press_samples` still marks the request time on a warm mic. The
[reply filter](flow_voice_chat.rs) excludes playback and gives the model
300 ms of context on automatic follow-ups. Verify a cold start, a delayed
service request and a quiet first word followed by a pause. Check that
the [Voice chat helper](../src/input.rs) receives levels even in silence.
The microphone can still be starting when the service accepts a request.
Only the Listening cue waits for input to settle. Ordinary dictation
must keep its pre-roll. Verify the owner check on the staged voice-pause
route, the continuing level stream, sample offsets on both sides of a cut
and cancellation while the speech worker is busy.

Apply [Grill me](grill-me.patch) before [Hands-free conversation](hands-free.patch). Check the per-Mac default, Labs
card and search entry. The native workspace bridge passes the availability
flag from [Flow panes](flow_panes.rs) to [Ask](../desktop/Integration.swift).
Check the argument order, including the mic name and Bluetooth preference,
and revisit Ask after toggling either Lab. Compare [the C declarations](ConversationMic.h)
against the upstream Swift voice-processing exports. Verify duplex device
selection on a Mac with separate mic and speaker IDs. The staged bridge
selects and checks input bus 1 after enabling VoiceProcessingIO. Bus 0
then controls the output. Retain the native planar Float32 format on
nine-channel inputs and verify that the tap delivers channel zero.
Check that a stopped capture closes its callback gate and that local streams
accept 16 kHz mono signed PCM with the current dictation model.

Apply [the detector hook](vad.patch) in staging. [Ask](flow_vad.rs) owns a
Silero session per active mic and reuses the CPU loader, detector threshold,
model checksum and streaming resampler. Keep model loading and scoring on
the serial capture worker. Verify that a missing model stays offline and
partial frames survive across taps. To check real speech at 16, 44.1 and
48 kHz, run `integration/test.sh` with `FLOW_TEST_VAD=1` and
`HEX_VAD_MODEL` set to the installed Silero GGUF. This test copies only the
model to its temporary profile and uses a bundled speech fixture.

[Annotate routing](../docs/annotate-routing.md) adds a review destination
in the editor and capsule. Keep the OpenCode discovery and queue separate
from the reviewed Ask destination. On macOS run `integration/test.sh` to
test the staged desktop with the linked Swift workspace. The eight Flow
[visual references](golden/) cover the branded permission notices and the
additional destination in light and dark appearance. Compare changes against
the actual render before updating those files. Keep upstream fixtures intact.

Apply the [Compact sidebar Lab](sidebar-lab.patch), [layout](sidebar.patch)
and [tests](sidebar-tests.patch) after Annotate in [staging](stage.sh). Check both
positions of the switch with and without New settings window. Verify icon
names, keyboard navigation, selection and hover help. Verify the compact
colors in both themes, including tiles, version and update controls. Match the footer to
`CFBundleShortVersionString` in [Flow Voice’s Info.plist](../desktop/Info.plist).
Keep the engine version intact and retain the Hex credits in Labs and What's new.
The sidebar choice stays local so older linked Macs can still read their
settings. Check the Labs catalogue and translations alongside the staged
command descriptions in `integration/test.sh`.

Apply [the shared header](header.patch) before Continuous dictation. [Panel actions](flow_header.rs)
use the existing Appearance Lab, the native Google sheet and a cached Google
thumbnail or fallback initial. Check the header in both settings layouts, setup screens and embedded
workspaces. Verify that General shows the active choice after changing the
provider, model or reasoning effort. The host uses the shared registry for
availability and labels. The bundled helper resolves and validates the
selected CLI again before running it. Keep CLI invocations out of views.

## Verify

Run from the Flow root using Bash, Git, tar, shasum and standard Unix tools.
The first command checks local bytes, paths and executable bits offline.
The second also compares the release tag, commit and exported files against
an independent local Hex repository with the release tag available.

```sh
integration/source.sh verify
integration/source.sh verify "$HEX_CHECKOUT"
```

The lock detects local drift. Check the full commit against the upstream
release independently before accepting a new pin. Verification does not
authenticate the source of a tag.

## Prepare a dedicated update PR

1. Start from a clean snapshot. Review upstream release notes, changes to
   Cargo dependencies, build scripts, notices and test fixtures. Review the
   import list for new files or retired paths. Keep unrelated changes separate.
2. Set `HEX_CHECKOUT` to the local upstream repository, `TAG` to the release
   tag and `COMMIT` to its independently checked 40-character commit. The
   importer reads committed objects only and refuses to replace a modified
   snapshot.

   ```sh
   integration/source.sh refresh "$HEX_CHECKOUT" "$TAG" "$COMMIT"
   integration/source.sh verify "$HEX_CHECKOUT"
   ```

3. Inspect the imported files, including binaries, licenses and ignored
   paths. Apply the Flow patches in a fresh build copy. Resolve conflicts in
   the patches, keeping upstream bytes intact. Rebuild, run the desktop and
   Rust checks in the [README](../README.md) and record observed compatibility
   and untested paths in the PR.
4. Flow's top-level ignore rules exclude audio. The verified path list
   includes only snapshot files, including the upstream UI sounds and
   synthetic test fixtures. Stage removals and those exact paths from the
   Flow root, then review the staged diff. Stage patch or documentation changes
   separately when applicable.

   ```sh
   set -o pipefail
   # For updates to an already tracked snapshot only
   git add -u -- upstream/hex
   integration/source.sh paths | git add -f --pathspec-from-file=- --pathspec-file-nul
   git add -- integration/source.lock integration/source.sh integration/UPSTREAM.md
   git diff --cached --stat
   ```

5. Verify again in a fresh checkout to catch ignored or altered inputs.
   Follow the repository's branch protection and PR instructions. Include
   the tag, commit, verification results, patch changes and rollback steps.
   To roll back, revert the update together with any matching patch changes
   through a PR and rerun verification.
