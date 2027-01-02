# Windows parity checklist

Reviewed all 72 Mac references from PR #18. **0 Matched · 65 Partial · 5 Missing · 2 Platform-specific.** 65 Windows counterparts captured. Visual and behavioral parity remains open.

The Windows host embeds the native voice panes in the WPF shell. Live windows show that integration. Rune scenes use a standalone Windows renderer with synthetic feature states and sample bindings. Its rail and enabled capabilities can differ from the installed shell. The [live Annotate window](screens/windows-annotate.jpg) uses the native Windows host. Populated annotation examples below are renderer fixtures. WPF fixtures render actual controls on a private desktop or offscreen. The listening and meeting states use synthetic data, and the account examples use fictional identities. These images do not establish microphone, provider, Google, or permission behavior.

Partial means an implementation or visual counterpart exists with outstanding differences or tests. Missing means there is no integrated equivalent. Platform-specific identifies the Apple audio driver itself. Windows system-wide voice filtering remains unavailable. A match requires visual review and functional evidence. The verification column describes the evidence for each state, separately from implementation.

| Reference | Source | Capture | Visual or functional difference | Remaining work | Implementation | Verification |
|---|---|---|---|---|---|---|
| 1 flow-compact | [Mac](../mac-ui/screens/flow-compact.png) | [Windows](screens/flow-compact.png) | Compact actions above Home and footer icons | Align footer version and account placement | Partial | Partial · WPF fixture |
| 2 flow-general-full | [Mac](../mac-ui/screens/flow-general-full.png) | [Windows](screens/flow-general-full.png) | Full General via renderer, synthetic values | Bring row grouping and footer into shared shell | Partial | Partial · Rune scene |
| 3 flow-general | [Mac](../mac-ui/screens/flow-general.png) | [Windows](screens/flow-general.jpg) | Live child pane with missing-model state | Match status order and top toolbar | Partial | Partial · Live window |
| 4 flow-home | [Mac](../mac-ui/screens/flow-home.png) | [Windows](screens/flow-home.png) | Usage cards, shortcut and recent list | Match welcome, notification and account affordances | Partial | Partial · WPF fixture |
| 5 flow-modes | [Mac](../mac-ui/screens/flow-modes.png) | [Windows](screens/flow-modes.png) | Native style and app-rule toggles | Match preview actions and test new rule creation | Partial | Partial · WPF fixture |
| 6 flow-output | [Mac](../mac-ui/screens/flow-output.png) | [Windows](screens/flow-output.jpg) | Live Output uses platform-dependent options | Verify all transformations and style previews | Partial | Partial · Live window |
| 7 flow-recovery | [Mac](../mac-ui/screens/flow-recovery.png) | [Windows](screens/flow-recovery.png) | Recovery Lab visible in filtered scene | Verify recovery after interruption through the live pane | Partial | Partial · Rune scene |
| 8 flow-scratchpad | [Mac](../mac-ui/screens/flow-scratchpad.png) | [Windows](screens/flow-scratchpad.png) | Five local encrypted drafts and transform handoff | Match draft toolbar and editor dimensions | Partial | Partial · WPF fixture |
| 9 flow-styles | [Mac](../mac-ui/screens/flow-styles.png) | [Windows](screens/flow-styles.png) | Preset cards, limited correction and processing rows | Integrate individual rule editing and switches | Partial | Partial · WPF fixture |
| 10 flow-transforms | [Mac](../mac-ui/screens/flow-transforms.png) | [Windows](screens/flow-transforms.png) | Preview and custom prompt with different history actions | Wire selection and named transforms | Partial | Partial · WPF fixture |
| 11 flow-whatsnew | [Mac](../mac-ui/screens/flow-whatsnew.png) | [Windows](screens/flow-whatsnew.jpg) | Live release list differs by platform | Match footer actions and row spacing | Partial | Partial · Live window |
| 12 general-light | [Mac](../mac-ui/screens/general-light.png) | [Windows](screens/general-light.jpg) | Live light mode with Windows model state | Verify toolbar and selection contrast | Partial | Partial · Live window |
| 13 mac-annotate | [Mac](../mac-ui/screens/mac-annotate.png) | [Windows](screens/mac-annotate.png) | Live empty library, populated scene uses sample data | Verify editing a synthetic capture | Partial | Partial · Rune scene |
| 14 mac-capture-annotate | [Mac](../mac-ui/screens/mac-capture-annotate.png) | [Windows](screens/mac-capture-annotate.png) | Windows Annotate settings use two tabs | Verify retention and export on a synthetic capture | Partial | Partial · Rune scene |
| 15 mac-history-empty | [Mac](../mac-ui/screens/mac-history-empty.png) | [Windows](screens/mac-history-empty.png) | Empty state in history renderer | Verify in integrated shell | Partial | Partial · Rune scene |
| 16 mac-history-search | [Mac](../mac-ui/screens/mac-history-search.png) | [Windows](screens/mac-history-search.png) | Filtered synthetic history | Verify keyboard result navigation | Partial | Partial · Rune scene |
| 17 mac-history-types | [Mac](../mac-ui/screens/mac-history-types.png) | — | No matching history type menu captured | Complete and exercise the type selector | Missing | Missing · No Windows capture |
| 18 mac-history | [Mac](../mac-ui/screens/mac-history.png) | [Windows](screens/mac-history.png) | Synthetic selection and transcription details | Verify playback and restoration | Partial | Partial · Rune scene |
| 19 mac-labs-on | [Mac](../mac-ui/screens/mac-labs-on.png) | [Windows](screens/mac-labs-on.png) | Enabled Lab scene uses different available experiments | Verify enabled filter and badges | Partial | Partial · Rune scene |
| 20 mac-labs-search | [Mac](../mac-ui/screens/mac-labs-search.png) | [Windows](screens/mac-labs-search.png) | Search results from fixture catalog | Verify real search and clearing | Partial | Partial · Rune scene |
| 21 mac-labs | [Mac](../mac-ui/screens/mac-labs.png) | [Windows](screens/mac-labs.jpg) | Live Labs lists Windows features | Verify keyboard focus and disabled states | Partial | Partial · Live window |
| 22 mac-onboarding-permissions | [Mac](../mac-ui/screens/mac-onboarding-permissions.png) | [Windows](screens/mac-onboarding-permissions.png) | Windows microphone settings replaces macOS privacy prompt | Exercise denial and reauthorization on Windows | Partial | Partial · Rune scene |
| 23 mac-onboarding-ready | [Mac](../mac-ui/screens/mac-onboarding-ready.png) | [Windows](screens/mac-onboarding-ready.png) | Completion uses Windows key labels | Check launch at login after clean install | Partial | Partial · Rune scene |
| 24 mac-onboarding-sketch | [Mac](../mac-ui/screens/mac-onboarding-sketch.png) | [Windows](screens/mac-onboarding-sketch.png) | Synthetic example conversation | Verify timed onboarding transitions | Partial | Partial · Rune scene |
| 25 mac-onboarding-try | [Mac](../mac-ui/screens/mac-onboarding-try.png) | [Windows](screens/mac-onboarding-try.png) | Practice uses fixture keystrokes | Verify hold and successful insertion | Partial | Partial · Rune scene |
| 26 mac-onboarding-waiting | [Mac](../mac-ui/screens/mac-onboarding-waiting.png) | [Windows](screens/mac-onboarding-waiting.png) | Waiting scene uses synthetic preparation | Exercise retry and cancellation | Partial | Partial · Rune scene |
| 27 mac-onboarding | [Mac](../mac-ui/screens/mac-onboarding.png) | [Windows](screens/mac-onboarding.png) | Download progress scene | Exercise offline and interrupted downloads | Partial | Partial · Rune scene |
| 28 mac-paste-picker | [Mac](../mac-ui/screens/mac-paste-picker.png) | — | No equivalent paste picker captured | Implement and test keyboard placement | Missing | Missing · No Windows capture |
| 29 mac-screenshots-full | [Mac](../mac-ui/screens/mac-screenshots-full.png) | — | No full screenshot library | Integrate capture list and retention | Missing | Missing · No Windows capture |
| 30 mac-screenshots | [Mac](../mac-ui/screens/mac-screenshots.png) | — | No screenshot detail | Implement preview and editing | Missing | Missing · No Windows capture |
| 31 mac-settings-agent-setup | [Mac](../mac-ui/screens/mac-settings-agent-setup.png) | [Windows](screens/mac-settings-agent-setup.png) | Agent dialog rendered with synthetic tools | Verify supported Windows CLI installation states | Partial | Partial · Rune scene |
| 32 mac-settings-recording | [Mac](../mac-ui/screens/mac-settings-recording.png) | [Windows](screens/mac-settings-recording.png) | Shortcut recorder fixture | Verify conflicts and cancellation | Partial | Partial · Rune scene |
| 33 mac-settings-rows | [Mac](../mac-ui/screens/mac-settings-rows.png) | [Windows](screens/mac-settings-rows.png) | Alternate settings row grouping | Integrate with live sidebar and account | Partial | Partial · Rune scene |
| 34 mac-settings-vocabulary | [Mac](../mac-ui/screens/mac-settings-vocabulary.png) | [Windows](screens/mac-settings-vocabulary.png) | Vocabulary editor fixture | Verify add, remove and validation | Partial | Partial · Rune scene |
| 35 mac-shortcuts-full | [Mac](../mac-ui/screens/mac-shortcuts-full.png) | [Windows](screens/mac-shortcuts-full.png) | Full shortcut catalog includes fixture bindings | Filter to active Windows bindings | Partial | Partial · Rune scene |
| 36 mac-shortcuts | [Mac](../mac-ui/screens/mac-shortcuts.png) | [Windows](screens/mac-shortcuts.png) | Conditional shortcut page with fixture bindings | Verify availability from both Labs flags | Partial | Partial · Rune scene |
| 37 mac-sidebar-search | [Mac](../mac-ui/screens/mac-sidebar-search.png) | [Windows](screens/mac-sidebar-search.png) | Search filters destinations including mic | Add individual setting results and jump targets | Partial | Partial · WPF fixture |
| 38 mac-voice-filter-full | [Mac](../mac-ui/screens/mac-voice-filter-full.png) | — | Apple audio driver unavailable on Windows | Specify Windows virtual audio routing separately | Platform-specific | Platform-specific · No Windows capture |
| 39 mac-voice-filter | [Mac](../mac-ui/screens/mac-voice-filter.png) | — | Apple driver configuration unavailable | Document native device permissions and routing | Platform-specific | Platform-specific · No Windows capture |
| 40 meetings-calls | [Mac](../mac-ui/screens/meetings-calls.png) | [Windows](screens/meetings-calls.png) | Synthetic call rules dialog | Verify real app discovery and per-app prompts | Partial | Partial · Rune scene |
| 41 meetings-chapters | [Mac](../mac-ui/screens/meetings-chapters.png) | [Windows](screens/meetings-chapters.png) | Demo chapters and transcript | Verify chapter selection and seeking | Partial | Partial · Rune scene |
| 42 meetings-empty | [Mac](../mac-ui/screens/meetings-empty.png) | [Windows](screens/meetings-empty.jpg) | Live no-meetings panel | Match integrated toolbar and keyboard focus | Partial | Partial · Live window |
| 43 meetings-off | [Mac](../mac-ui/screens/meetings-off.png) | [Windows](screens/meetings-off.png) | Disabled meeting setup fixture | Verify enabling and consent persistence | Partial | Partial · Rune scene |
| 44 meetings-recording | [Mac](../mac-ui/screens/meetings-recording.png) | [Windows](screens/meetings-recording.png) | Synthetic recording and timeline | Exercise real audio and interruption | Partial | Partial · Rune scene |
| 45 meetings-settings-full | [Mac](../mac-ui/screens/meetings-settings-full.png) | [Windows](screens/meetings-settings-full.png) | Full preferences fixture | Validate all export paths and retention | Partial | Partial · Rune scene |
| 46 meetings-settings | [Mac](../mac-ui/screens/meetings-settings.png) | [Windows](screens/meetings-settings.png) | Meeting settings fixture | Check provider and local recording controls | Partial | Partial · Rune scene |
| 47 meetings | [Mac](../mac-ui/screens/meetings.png) | [Windows](screens/meetings.png) | Synthetic meeting list and detail | Verify playback, transcript edits and export | Partial | Partial · Rune scene |
| 48 accuracy | [Mac](../mac-ui/workspace/accuracy.png) | [Windows](workspace/accuracy.png) | Prompt, progress and record action | Match card typography and validate hardware | Partial | Partial · WPF fixture |
| 49 active | [Mac](../mac-ui/workspace/active.png) | [Windows](workspace/active.png) | Active launcher with separate floating window | Match stop controls and return focus | Partial | Partial · WPF fixture |
| 50 ask-grill | [Mac](../mac-ui/workspace/ask-grill.png) | [Windows](workspace/ask-grill.png) | Grill option, additional trust controls | Match starter actions without dropping consent | Partial | Partial · WPF fixture |
| 51 ask-project | [Mac](../mac-ui/workspace/ask-project.png) | [Windows](workspace/ask-project.png) | Project name plus explicit checkout trust | Match picker and composer layout | Partial | Partial · WPF fixture |
| 52 ask-reply | [Mac](../mac-ui/workspace/ask-reply.png) | [Windows](workspace/ask-reply.png) | Formatted reply with turn navigation | Verify long content and all formatting states | Partial | Partial · WPF fixture |
| 53 ask | [Mac](../mac-ui/workspace/ask.png) | [Windows](workspace/ask.png) | Project path input and Windows trust prompts | Match empty state, project picker and header | Partial | Partial · WPF fixture |
| 54 buttons | [Mac](../mac-ui/workspace/buttons.png) | [Windows](workspace/buttons.png) | Native buttons mode with launcher below | Match selector and action list | Partial | Partial · WPF fixture |
| 55 composer | [Mac](../mac-ui/workspace/composer.png) | [Windows](workspace/composer.png) | Single-row composer expands on typing | Check high-DPI placement and voice focus | Partial | Partial · WPF fixture |
| 56 computer | [Mac](../mac-ui/workspace/computer.png) | [Windows](workspace/computer.png) | Desktop launcher and tools navigation | Match header and transitions | Partial | Partial · WPF fixture |
| 57 controls | [Mac](../mac-ui/workspace/controls.png) | [Windows](workspace/controls.png) | Inspected controls fill a draft after selection | Verify reinspection after switching a target | Partial | Partial · WPF fixture |
| 58 conversations | [Mac](../mac-ui/workspace/conversations.png) | [Windows](workspace/conversations.png) | Searchable saved chats popup | Match row metadata and dismissal | Partial | Partial · WPF fixture |
| 59 editor | [Mac](../mac-ui/workspace/editor.png) | [Windows](workspace/editor.png) | Separate task editor | Match toolbar, prompt and voice settings | Partial | Partial · WPF fixture |
| 60 history | [Mac](../mac-ui/workspace/history.png) | [Windows](workspace/history.png) | Local task search, retention and detail pages | Match row dates, reuse a goal and test populated pages | Partial | Partial · WPF + helper |
| 61 listening | [Mac](../mac-ui/workspace/listening.png) | [Windows](workspace/listening.png) | Synthetic listening indicator with Finish voice | Verify live capture and cancellation | Partial | Partial · WPF fixture |
| 62 permissions | [Mac](../mac-ui/workspace/permissions.png) | [Windows](workspace/permissions.png) | Windows controller and microphone checks | Check protected targets with per-window access | Partial | Partial · WPF fixture |
| 63 practice | [Mac](../mac-ui/workspace/practice.png) | [Windows](workspace/practice.png) | Win32 buttons and counters, no text field | Keep the button-only controller boundary and provide separate dictation practice | Partial | Partial · WPF fixture |
| 64 provider | [Mac](../mac-ui/workspace/provider.png) | [Windows](workspace/provider.png) | Provider selector and model settings | Match provider readiness and action labels | Partial | Partial · WPF fixture |
| 65 reply-voice | [Mac](../mac-ui/workspace/reply-voice.png) | [Windows](workspace/reply-voice.png) | Installed SAPI choice only, no Kanti setup | Implement supported optional voice installation | Partial | Partial · WPF fixture |
| 66 setup | [Mac](../mac-ui/workspace/setup.png) | [Windows](workspace/setup.png) | Windows setup links and check again | Add explicit readiness for speech model and CLI | Partial | Partial · WPF fixture |
| 67 sync-conflict | [Mac](../mac-ui/workspace/sync-conflict.png) | [Windows](workspace/sync-conflict.png) | Paused sync diagnostic only | Implement safe conflict review and resolution | Partial | Partial · WPF fixture |
| 68 sync-linked | [Mac](../mac-ui/workspace/sync-linked.png) | [Windows](workspace/sync-linked.png) | Synthetic linked state with explicit sync consent | Match summary and details | Partial | Partial · WPF fixture |
| 69 sync | [Mac](../mac-ui/workspace/sync.png) | [Windows](workspace/sync.png) | Windows Desktop client file selection | Align instructions and dialog presentation | Partial | Partial · WPF fixture |
| 70 system-voice | [Mac](../mac-ui/workspace/system-voice.png) | [Windows](workspace/system-voice.png) | SAPI system default with preview | Verify installed voices across Windows editions | Partial | Partial · WPF fixture |
| 71 tools | [Mac](../mac-ui/workspace/tools.png) | [Windows](workspace/tools.png) | Task tools embedded in launcher | Match menu grouping and keyboard navigation | Partial | Partial · WPF fixture |
| 72 watches | [Mac](../mac-ui/workspace/watches.png) | — | No watch manager. The watcher requests 512 nodes and Windows permits at most 150 | Add a read-only observer that handles changes without relaxing action checks | Missing | Missing · No Windows capture |

## Local Windows evidence

- Built the staged MSVC host with locked dependencies. The filtered voice and recovery run passed 75 tests with one ignored. Rust fmt and Clippy passed. The default locked Rust suite passed 401 tests with eight ignored. Running the eight opt-in tests separately passed, including a synthetic Codex task, six browser tests and a foreground button test.
- Ran the sidebar in both themes and exercised seven native pages in the same window. Checked the encrypted draft round trip, including damaged storage. The private task journal opened through the bundled desktop bridge and toggled retention consent in an isolated profile.
- Rendered nine WPF client views in light and dark at 980 × 760 at 100%, 125% and 150% WPF root DPI and at 860 × 640 and 1170 × 840 at 100%. The short views require scrolling in Writing styles and Transforms. OS-wide DPI changes, multi-monitor moves and native-child scaling at all three settings remain unverified.
- Tested formatted replies, synthetic interruption, cancellation and browser review. Live Codex interpreted a disposable board and a two-window image fixture. Physical microphone, live call capture, hardware removal, a clean cold launch with no prior Notes session, and complete animation timing remain unverified.
- The local unsigned x64 development MSI upgraded from 0.1.33 to 0.1.36 and then 0.1.37. Payload, profile and encrypted sync checks passed. This is not release evidence for signed packages or other operating systems.

### Verification details

The encrypted draft fixture exercises two stale editors. A later writer cannot restore a tab another editor removed. A separate desktop protocol regression rejects changes based on stale task history consent. Minimizing the workspace now disarms listening even when the composer has its own window.

An early concurrent run missed Meetings. Navigation subsequently passed twice in sequence on the extracted 0.1.37 payload, including a check for lingering settings clients. The initial timeout remains unexplained. The native pipe fixture also timed out before its descendant reported progress. Reusing the warmed writer and suppressing creation of a descendant console passed six focused repetitions and the full suite with the original deadlines.

Run on an interactive Windows test desktop with an extracted layout, in separate PowerShell processes. Use disposable profiles for the shell and desktop scripts. The navigation script rejects an in-use installation.

```powershell
cargo +stable fmt --all -- --check
cargo +stable clippy --locked --all-targets -- -D warnings
cargo +stable test --locked
pwsh -NoProfile -STA -File scripts/windows-shell-smoke.ps1 $layout
pwsh -NoProfile -STA -File scripts/windows-navigation-smoke.ps1 $layout
powershell -NoProfile -STA -File scripts/windows-conversation-smoke.ps1 $layout
powershell -NoProfile -STA -File scripts/windows-workspace-smoke.ps1 $layout -TypedFinish
powershell -NoProfile -STA -File scripts/windows-desktop-smoke.ps1 $layout
```
