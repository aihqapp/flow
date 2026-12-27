# Google settings sync

## User decision

Use the existing Google desktop client for the private Flow Voice installation.
Start syncing on Google sign-in and keep settings current across computers while
the app is running. Include writing styles, app rules, custom Transform prompts
and supported Labs. This supersedes the first manual backup design. The original
Flow app and its account data are independent.

## Setup and everyday use

1. Open **General → Settings sync with Google** on the source Mac. If necessary,
   choose a Google Desktop OAuth client file. Enable the Drive API for the
   project. Keep client configuration out of the public repo and build exports.
2. Choose **Sign in with Google** and finish authorization in the system browser.
   This authorizes automatic transfer of eligible settings and prompt contents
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
- **Optional tools** checks Codex CLI sign-in, a saved Git project, the
  bundled controller, Accessibility, Meetings and calendar connection.
  The Git folder check does not authorize a project. Confirm trust in Ask.
  Review planner, target and sharing choices in Computer Use. Offline
  commands can run without Codex. Meetings opens the existing opt-in screen
  or meeting pane.

Opening a Flow pane dismisses the sheet. Return through **General → Settings
sync with Google** to check progress. These checks do not add any new fields
to the Drive schema. Project paths, access decisions and account credentials
stay on this Mac.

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

## Storage and recovery

The [desktop authorization flow](https://developers.google.com/identity/protocols/oauth2/native-app)
uses a random loopback port, request state and PKCE. Only the
[Drive application data scope](https://developers.google.com/workspace/drive/api/guides/appdata)
is requested. Each Mac keeps its own refresh token in the login Keychain.
Flow Voice verifies the account before resuming. Keep personal builds containing
a desktop client private. No account token is stored in the app bundle.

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
- `desktop/tests/live-sync.sh` runs two isolated instances of the signed engine.
  It exercises the production sync coordinator, real settings reads and writes,
  mode and prompt transfer, retention opt-outs, restart, offline retry, reverse
  changes and conflict resolution. Google responses are simulated.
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
- Sync across two physical Macs is a separate acceptance check. Windows
  desktop support is still pending.
