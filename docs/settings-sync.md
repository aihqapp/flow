# Google settings sync

## User decision

Use the existing Google desktop client for the private Flow Voice installation.
Start syncing on Google sign-in and keep settings current across computers while
the app is running. Include writing styles, app rules, custom Transform prompts
and supported Labs. This supersedes the first manual backup design. The original
Flow app and its account data are independent.

## Windows development build

Open **Google sync** from the sidebar, tray or Ask workspace. Select
**Sign in with Google**, choose a Desktop client JSON for the same project
used by the Mac and authorize Drive app data access in your browser.
A web client registered for a different application cannot be used here.
Keep the file private. Windows stores the login in Credential Manager.
Sign-in performs a read-only check. Flow verifies token refresh, confirms
the Drive account, follows page tokens and validates the Mac v2 records.
**Check Google connection** repeats the read-only inspection. A report of
compatible keys describes the portable schema. Some keys may be unavailable
or read-only on this particular Windows host.

Two-way sync requires **Enable sync** and a separate
confirmation. This can replace local values on first connection and publish
this device's settings to Drive. While enabled, the workspace checks for
local changes every three seconds and refreshes remote settings every
minute. Closing the workspace stops the timer. Choose **Resume sync when I
reopen the workspace** before enabling sync to restart it with the same
linked account. Pause, sign out or a conflict clears automatic resume.
Current Windows workspaces check the same account-specific authorization
before every sync. Pausing or replacing it stops older sessions on their
next check. Close older application versions before enabling sync.
Changes to usage alone can take a minute to appear.
Resolve conflicting settings on the Mac before retrying. If the account
has only a legacy v1 file, migrate it by syncing on a Mac first.

Windows sync covers supported sound, dictation, formatting, shortcut mode
and Labs preferences, typing speed, volume, global and per-app modes,
vocabulary, corrections and custom prompt text. Open **Synced prompts and
usage** after syncing to manage prompts and view account totals. A prompt edit
or deletion can reach other devices on the next sync. **Try Transform…**
opens a preview. Check the instructions and text before sending to the
named provider. No result is inserted automatically.

The Windows engine uses the same writing presets as the Mac when the
dictation style Lab is on. Per-mode overrides take priority. A Mac bundle
identifier alone cannot identify a Windows process. Add a Windows app rule
or use a shared site rule. Clearing an override returns to the global preset.
The first connected account can import aggregate counts from retained
Windows History. The next account starts fresh after sign-out. Windows
contributes word, duration and dictation counts without transcripts. History
that expires before sync, disabled History and cancelled entries cannot
contribute. Deleting History does not subtract totals already contributed.
Shortcut keys, history, permissions, provider settings, commands and credentials
stay local. Each computer updates only its own v2 replica.
If a remote update changes app rules or mode order while a local mode uses
a custom command or an enabled rewrite provider, sync pauses before applying
or publishing changes. Review routing and permissions locally before retrying.
The Windows checkpoint and local preference backup use current-user DPAPI.
A successful read-only check does not verify a live two-way transfer.
With explicit opt-in, run `pwsh -File scripts/windows-live-drive.ps1 -Live`
on a linked profile. It uses a unique test filename, two disposable device
identities and synthetic settings, prompts and usage. It removes its test
files and compares the original version listing. The fixture is compiled
separately and never shipped in Flow.

The live fixture interrupts the second device twice, after publication and
after applying its patch. Reloading the serialized checkpoint must find the
same replica, restore the target and count the contribution once. The test
uses an in-memory settings host. A version change during upload requires an
unchanged file set apart from the expected addition, identical contents for
changed peers and a stable listing. The write is never replayed on that path.

### Windows Home

Choose **Home** in the workspace for this PC's retained dictation counts,
time saved at your typing speed, and a separate view of the last synced
account totals. These views overlap. The optional **Voice accuracy lab**
scores the same five English sentences as the Mac. Captures use the private
Ask path. Only a completed score and its timestamp are eligible to sync,
and only under the account authorization active when the score is saved.
The latest measurement wins, even if it has a lower score. The lab switch
and the test text remain local.

## Setup and everyday use on Mac

1. Open the account control beside the bell in the top right of any pane. If necessary,
   choose a Google Desktop OAuth client file. Enable the Drive API for the
   project. Keep client configuration out of the public repo and build exports.
2. Choose **Sign in with Google** and finish authorization in the system browser.
   This authorizes automatic transfer of Home figures, eligible settings and prompt contents
   to the selected account. Wait until a successful sync appears.
3. Launch a configured Flow Voice build on another Mac and use the same Google
   account and project. Matching cloud values take precedence on first connection.
   Local items without a remote counterpart are added. Local-only modes keep
   their relative order after the account’s modes. If linked Macs later create
   different prompts with the same name, choose which version to keep.
   Inspect the list of Labs that need device-specific attention.
4. Changes made locally are checked about every three seconds. Remote changes
   are checked about once a minute, or immediately with **Sync now**. Closing
   the sheet keeps sync running. Quitting the application stops the timer.
   Sign out to remove the saved local sign-in. This keeps the current local
   settings and remote data. Sign-out does not revoke the shared Google client.

## Finish setting up this Mac

The linked Google sheet checks this Mac when opened. It refreshes on return
from another app and offers **Check again**. If sync finds a conflict, resolve
it in the sheet first. The checklist does not block dictation or enable a Lab.

- **Dictation** checks the live listener for Microphone, Accessibility and
  speech model readiness. Follow the permission prompts or use the model
  picker to select or download a model. A selected name alone is insufficient.
- **Recording and screen access** shows local choices for saved audio and
  Local OCR, plus supported local Labs enabled on another installation.
  **Show in Labs** opens the exact card. Screen Recording is a separate
  permission for OCR and optional screenshots.
- **Optional tools** checks the selected CLI installation, Codex sign-in when selected, a saved Git project, the
  bundled controller, Accessibility, Meetings and calendar connection.
  The Git folder check does not authorize a project. Confirm trust in Ask.
  Review planner, target and sharing choices in Computer Use. Offline
  commands can run without any CLI. Meetings opens the existing opt-in screen
  or meeting pane.

Opening a Flow pane dismisses the sheet. Return through **General → Settings
sync with Google** to check progress. These checks do not add any new fields
to the Drive schema. Project paths, access decisions, the AI provider choice,
the automatic CLI routing and Grill me Labs, and account credentials stay
on this Mac. Drive sync excludes Ask conversations and interview decisions.

## What travels

| Group | Automatic | Review on each computer |
|---|---|---|
| Writing | Global style, ordered application and site modes, per-mode styles, per-mode vocabulary, replacements, built-in transformations, rewrite instruction text and saved Transform prompts | A changed provider prompt arrives disabled. Check provider setup before enabling it. Shared Vocabulary, custom scripts and per-mode speech models are local. |
| Dictation | Supported shortcuts, sound and display preferences, shorthand phrases, formatting and eligible Labs | Microphones, audio storage, transcription assets, model downloads, OS permissions and external integrations |
| Meetings and capture | Supported UI, formatting, export presentation and playback options | Recording policies, retention, calendar accounts, media, destinations, screen context, device-specific and consent-sensitive options |
| Private content | User-authored instructions, terms and signature text are settings. Keep secrets out of them. | Raw audio, history, Scratchpad drafts, screenshots, Ask conversations, repo trust, Computer Use permissions and credentials |

The [allowlist](../desktop/SettingsSync.swift) and the current engine's writable,
available flags decide which settings can transfer. Only names of other enabled
Labs are reported for device review. New upstream features require an explicit
schema review before automatic transfer. Cloud data never supplies a file path
or code to run. If a mode has local-only dependencies, check them after restoring.

## Home measurements

Each device contributes a running word count, dictation count and recorded
duration, the corresponding figures for its latest local calendar day, and
the latest saved Voice accuracy percentage and measurement time if available.
The optional field in the v2 record contains a random source ID and numbers.
No audio, transcript, application name or test response accompanies them.
The Voice accuracy switch and shortcut tip dismissal are local choices.

Home sums distinct sources once. A repeat sync, restart or duplicate device
record with the same source cannot add the same contribution twice. Today's
figures use matching local calendar dates. The score with the latest timestamp
wins. Each Mac estimates saved time using its current typing speed. Counts
and scores are available offline and update after a successful exchange.
The recent dictations list and its daily counts come from local History only.

On first use, Flow takes the fuller count for each available day in History
and the enabled Dictation stats ledger, excluding known cancellations.
Missing days cannot be reconstructed. The new counters have no age
limit. They survive History clearing, deletion and automatic expiration.
History off pauses new counts. Turning off the accuracy Lab hides its score.
Sign-out hides account figures and retains the account's private cache.
Usage recorded while signed out joins the next account to sync. Other linked
accounts' contributions remain separate. Remote recovery requires access to
the same Google account and Drive application data.

## Previous Flow totals

A one-time migration can add older counters without importing History.
Confirm that the old profile represents separate use. The original counters
contain no event IDs, so an overlap with previously recorded speech cannot
be removed from those numbers automatically.

Complete Google Sync and quit Flow Voice first. From the checkout, compile
the maintenance command and supply the original word count and speech
duration in milliseconds. Never pass profile contents or rounded hours.

```sh
(
  set -eu
  work=$(mktemp -d)
  trap 'rm -r "$work"' EXIT
  swiftc -swift-version 5 -parse-as-library desktop/Settings{Store,Drive,Sync}.swift \
    desktop/FlowMetrics.swift desktop/tools/ImportTotals.swift -o "$work/import-totals"
  "$work/import-totals" "$WORDS" "$SPEECH_MILLISECONDS"
)
```

Reopen Flow Voice and click the account icon to check **Settings sync** for the synced
import count. Each v2 replica may carry the same optional `oldFlowV1`
field containing only words and milliseconds. Home adds it once per
linked account, outside the per-device totals. Repeating an identical
import has no effect. A different snapshot is refused. These numbers
have no expiry and do not affect today, dictation counts or reading scores.
A fresh Mac restores the snapshot through the same Google account.

## Storage and recovery

The [desktop authorization flow](https://developers.google.com/identity/protocols/oauth2/native-app)
uses a random loopback port, request state and PKCE. Only the
[Drive application data scope](https://developers.google.com/workspace/drive/api/guides/appdata)
is requested. Each Mac keeps its own refresh token in the login Keychain.
Flow Voice verifies the account before resuming. Keep personal builds containing
a desktop client private. No account token is stored in the app bundle.

The same verified Drive account response supplies the optional display name
and photo link. Flow requests the thumbnail separately without the Drive
token or cookies. It accepts JPEG, PNG and WebP images up to 256 KiB from
Google image hosts. The header and account sheet share a cropped copy
stored in `google-avatar.json` on this Mac. Sign-out removes that file.
The photo stays out of the settings record. If the photo is missing or
unavailable, sync continues and the account control remains accessible.

Each installation writes one version 2 record in the application's Drive space.
Versions are compared for each setting, mode or prompt without relying on clock
agreement. Prompt and mode deletions carry a revision so an older computer
cannot simply recreate them. The old Flow Voice v1 backup can seed an empty
sync space. The original Flow backup is never read or changed.

An unresolved conflict pauses automatic changes. Review the item names and
choose this Mac's edits or the other device's edits for the listed conflicts.
If inputs change while resolving, refresh the list before retrying. The engine
validates a single settings patch. Prompts are replaced separately with an
atomic file write. Account-specific checkpoints and a single pre-restore
copy of portable values stay in private files in the Flow Voice profile.
The checkpoint advances only after the applied values have been checked.
If a network request fails, leave the app running to retry. Reconnect if the
Google authorization expired. Conflict resolution and restores are local to
the chosen binding. Signing into a different account can upload this Mac's
current settings, so check the account before proceeding.

## Test evidence and open checks

- The linked main app showed the same imported count on two consecutive
  successful Google Sync receipts. A relaunch kept the combined Home
  total. In the simulated three-profile test, two copies of the same
  snapshot contributed once after fresh restore. Tests cover both startup
  orders when retained History overlaps the recovering device’s counters.

- Two signed profiles with simulated Drive restored Home totals and a
  score, added offline usage once, repeated the exchange across relaunches
  and updated just the score without editing preferences. Unit tests covered
  a missing local metrics file, distinct accounts and duplicate sources.
  The installed signed app imported the available counts on upgrade, then
  reported a completed sync in the linked Google sheet. Recovery through
  live Drive on a second physical Mac remains unverified.

- `desktop/tests/MacSetupTest.swift` covers sign-in visibility, permission
  and model states, local opt-outs, unavailable Labs and optional tools.
  `desktop/tests/live-setup.sh` drives the native sheet in a signed, linked
  offline fixture and verifies navigation with the original toggles intact.
- A fresh profile on one Mac completed real browser sign-in using a
  separate Keychain service and a distinct device ID. The test build
  read existing Drive records and restricted writes to an isolated device
  record without preference edits. Ten values changed from defaults.
  All 188 portable entries matched, including 107 Labs settings. Local OCR
  and the virtual microphone mode stayed local. The checklist opened both
  Labs destinations, Ask, Computer Use, Meetings and the model picker.
  After relaunch it resumed from Keychain and recognized the model
  downloaded during onboarding. Sign-out hid the checklist. The test
  credential and device record were removed and the original Drive
  versions stayed unchanged. This Mac already had OS permissions.
- A separate disposable sign-in run used a simulated Google response,
  in-memory credentials and the real settings engine. Delaying Drive
  exposed a stale Meetings row. After the fix, the checklist showed the
  restored choice on first display and disappeared on sign-out. The
  installed app separately resumed a real linked account, reported a
  successful sync and rechecked local setup. These runs did not change OS
  permissions, trigger a second real Google consent or download a model.

- `desktop/test.sh` exercises an actual loopback callback with a simulated browser,
  token refresh, incorrect scopes, typed fields, malformed responses,
  concurrent updates, edit versus delete, and restart-safe merge behavior.
- `desktop/tests/live-sync.sh` runs three isolated instances of the signed engine.
  It exercises the production sync coordinator, real settings reads and writes,
  mode and prompt transfer, retention opt-outs, restart, offline retry, reverse
  changes, conflict resolution and fresh restore of an old Flow snapshot. Google responses are simulated.
- The signed private installation completed Google sign-in, uploaded its
  record and reconnected after an upgrade with macOS Keychain approval. A
  second profile on the same Mac reused the linked installation identity
  with an empty baseline. Nine divergent preferences were restored from
  Drive. All 188 entries matched the source checkpoint, including 107 Labs
  settings. The source contained no app-specific modes or saved prompts.
- A separate live Drive test used three disposable desktop profiles on one
  Mac, one linked Google session and unique test filenames in app data.
  A temporary runner used the desktop sync timers and coordinator. A created
  a Casual style for TextEdit and a multiline Jira Transform prompt. B
  restored both on its first sync, changed the style to Notes and revised
  the prompt. A received both edits after 54 seconds. A deleted both and
  B removed them after 19 seconds. These timings describe one run.
  A third blank profile applied the deletions. Restarting all three sync
  coordinators caused no conflicts, rewrites or reappearing items. After
  cleanup, Drive returned no test files and each test ID returned 404.
  The ordinary sync file versions and local preferences were unchanged.
- macOS may request Keychain access again after a local signing change.
  Only approve prompts for the expected installed app and Google sign-in
  item. Keychain operations run outside the UI thread.
- Sync across two physical Macs and live Mac-to-Windows convergence remain
  separate acceptance checks.
