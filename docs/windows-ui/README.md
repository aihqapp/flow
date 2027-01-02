# Windows and Mac comparison

Reviewed all 72 Mac references from PR #18. **0 Matched · 65 Partial · 5 Missing · 2 Platform-specific.** 65 Windows counterparts captured. Visual and behavioral parity remains open.

[Screen-by-screen differences and verification](parity-report.md) · [Mac reference](../mac-ui/README.md)

The Windows host embeds the native voice panes in the WPF shell. Live windows show that integration. Rune scenes use a standalone Windows renderer with synthetic feature states and sample bindings. Its rail and enabled capabilities can differ from the installed shell. The [live Annotate window](screens/windows-annotate.jpg) uses the native Windows host. Populated annotation examples below are renderer fixtures. WPF fixtures render actual controls on a private desktop or offscreen. The listening and meeting states use synthetic data, and the account examples use fictional identities. These images do not establish microphone, provider, Google, or permission behavior.

## Before and after

| Workspace | Before · 0.1.33 | After |
|---|---|---|
| home | ![Before](before/home.png) | ![After](screens/windows-home.png) |
| compact-sidebar | ![Before](before/compact-sidebar.png) | ![After](screens/windows-compact-sidebar.png) |
| ask | ![Before](before/ask.png) | ![After](screens/windows-ask.png) |
| computer-use | ![Before](before/computer-use.png) | ![After](screens/windows-computer-use.png) |
| writing-styles | ![Before](before/writing-styles.png) | ![After](screens/windows-writing-styles.png) |
| scratchpad | ![Before](before/scratchpad.png) | ![After](screens/windows-scratchpad.png) |
| transforms | ![Before](before/transforms.png) | ![After](screens/windows-transforms.png) |
| google-sync | ![Before](before/google-sync.png) | ![After](screens/windows-google-sync.png) |
| settings-search-mic | ![Before](before/settings-search-mic.png) | ![After](screens/windows-settings-search-mic.png) |

## Live Annotate

![Windows Annotate in the integrated shell](screens/windows-annotate.jpg)

## Reference gallery

| State | macOS | Windows |
|---|---|---|
| 1 flow-compact<br>Partial<br>WPF fixture | ![Mac flow-compact](../mac-ui/screens/flow-compact.png) | ![Windows flow-compact](screens/flow-compact.png) |
| 2 flow-general-full<br>Partial<br>Rune scene | ![Mac flow-general-full](../mac-ui/screens/flow-general-full.png) | ![Windows flow-general-full](screens/flow-general-full.png) |
| 3 flow-general<br>Partial<br>Live window | ![Mac flow-general](../mac-ui/screens/flow-general.png) | ![Windows flow-general](screens/flow-general.jpg) |
| 4 flow-home<br>Partial<br>WPF fixture | ![Mac flow-home](../mac-ui/screens/flow-home.png) | ![Windows flow-home](screens/flow-home.png) |
| 5 flow-modes<br>Partial<br>WPF fixture | ![Mac flow-modes](../mac-ui/screens/flow-modes.png) | ![Windows flow-modes](screens/flow-modes.png) |
| 6 flow-output<br>Partial<br>Live window | ![Mac flow-output](../mac-ui/screens/flow-output.png) | ![Windows flow-output](screens/flow-output.jpg) |
| 7 flow-recovery<br>Partial<br>Rune scene | ![Mac flow-recovery](../mac-ui/screens/flow-recovery.png) | ![Windows flow-recovery](screens/flow-recovery.png) |
| 8 flow-scratchpad<br>Partial<br>WPF fixture | ![Mac flow-scratchpad](../mac-ui/screens/flow-scratchpad.png) | ![Windows flow-scratchpad](screens/flow-scratchpad.png) |
| 9 flow-styles<br>Partial<br>WPF fixture | ![Mac flow-styles](../mac-ui/screens/flow-styles.png) | ![Windows flow-styles](screens/flow-styles.png) |
| 10 flow-transforms<br>Partial<br>WPF fixture | ![Mac flow-transforms](../mac-ui/screens/flow-transforms.png) | ![Windows flow-transforms](screens/flow-transforms.png) |
| 11 flow-whatsnew<br>Partial<br>Live window | ![Mac flow-whatsnew](../mac-ui/screens/flow-whatsnew.png) | ![Windows flow-whatsnew](screens/flow-whatsnew.jpg) |
| 12 general-light<br>Partial<br>Live window | ![Mac general-light](../mac-ui/screens/general-light.png) | ![Windows general-light](screens/general-light.jpg) |
| 13 mac-annotate<br>Partial<br>Rune scene | ![Mac mac-annotate](../mac-ui/screens/mac-annotate.png) | ![Windows mac-annotate](screens/mac-annotate.png) |
| 14 mac-capture-annotate<br>Partial<br>Rune scene | ![Mac mac-capture-annotate](../mac-ui/screens/mac-capture-annotate.png) | ![Windows mac-capture-annotate](screens/mac-capture-annotate.png) |
| 15 mac-history-empty<br>Partial<br>Rune scene | ![Mac mac-history-empty](../mac-ui/screens/mac-history-empty.png) | ![Windows mac-history-empty](screens/mac-history-empty.png) |
| 16 mac-history-search<br>Partial<br>Rune scene | ![Mac mac-history-search](../mac-ui/screens/mac-history-search.png) | ![Windows mac-history-search](screens/mac-history-search.png) |
| 17 mac-history-types<br>Missing<br>No Windows capture | ![Mac mac-history-types](../mac-ui/screens/mac-history-types.png) | No equivalent capture |
| 18 mac-history<br>Partial<br>Rune scene | ![Mac mac-history](../mac-ui/screens/mac-history.png) | ![Windows mac-history](screens/mac-history.png) |
| 19 mac-labs-on<br>Partial<br>Rune scene | ![Mac mac-labs-on](../mac-ui/screens/mac-labs-on.png) | ![Windows mac-labs-on](screens/mac-labs-on.png) |
| 20 mac-labs-search<br>Partial<br>Rune scene | ![Mac mac-labs-search](../mac-ui/screens/mac-labs-search.png) | ![Windows mac-labs-search](screens/mac-labs-search.png) |
| 21 mac-labs<br>Partial<br>Live window | ![Mac mac-labs](../mac-ui/screens/mac-labs.png) | ![Windows mac-labs](screens/mac-labs.jpg) |
| 22 mac-onboarding-permissions<br>Partial<br>Rune scene | ![Mac mac-onboarding-permissions](../mac-ui/screens/mac-onboarding-permissions.png) | ![Windows mac-onboarding-permissions](screens/mac-onboarding-permissions.png) |
| 23 mac-onboarding-ready<br>Partial<br>Rune scene | ![Mac mac-onboarding-ready](../mac-ui/screens/mac-onboarding-ready.png) | ![Windows mac-onboarding-ready](screens/mac-onboarding-ready.png) |
| 24 mac-onboarding-sketch<br>Partial<br>Rune scene | ![Mac mac-onboarding-sketch](../mac-ui/screens/mac-onboarding-sketch.png) | ![Windows mac-onboarding-sketch](screens/mac-onboarding-sketch.png) |
| 25 mac-onboarding-try<br>Partial<br>Rune scene | ![Mac mac-onboarding-try](../mac-ui/screens/mac-onboarding-try.png) | ![Windows mac-onboarding-try](screens/mac-onboarding-try.png) |
| 26 mac-onboarding-waiting<br>Partial<br>Rune scene | ![Mac mac-onboarding-waiting](../mac-ui/screens/mac-onboarding-waiting.png) | ![Windows mac-onboarding-waiting](screens/mac-onboarding-waiting.png) |
| 27 mac-onboarding<br>Partial<br>Rune scene | ![Mac mac-onboarding](../mac-ui/screens/mac-onboarding.png) | ![Windows mac-onboarding](screens/mac-onboarding.png) |
| 28 mac-paste-picker<br>Missing<br>No Windows capture | ![Mac mac-paste-picker](../mac-ui/screens/mac-paste-picker.png) | No equivalent capture |
| 29 mac-screenshots-full<br>Missing<br>No Windows capture | ![Mac mac-screenshots-full](../mac-ui/screens/mac-screenshots-full.png) | No equivalent capture |
| 30 mac-screenshots<br>Missing<br>No Windows capture | ![Mac mac-screenshots](../mac-ui/screens/mac-screenshots.png) | No equivalent capture |
| 31 mac-settings-agent-setup<br>Partial<br>Rune scene | ![Mac mac-settings-agent-setup](../mac-ui/screens/mac-settings-agent-setup.png) | ![Windows mac-settings-agent-setup](screens/mac-settings-agent-setup.png) |
| 32 mac-settings-recording<br>Partial<br>Rune scene | ![Mac mac-settings-recording](../mac-ui/screens/mac-settings-recording.png) | ![Windows mac-settings-recording](screens/mac-settings-recording.png) |
| 33 mac-settings-rows<br>Partial<br>Rune scene | ![Mac mac-settings-rows](../mac-ui/screens/mac-settings-rows.png) | ![Windows mac-settings-rows](screens/mac-settings-rows.png) |
| 34 mac-settings-vocabulary<br>Partial<br>Rune scene | ![Mac mac-settings-vocabulary](../mac-ui/screens/mac-settings-vocabulary.png) | ![Windows mac-settings-vocabulary](screens/mac-settings-vocabulary.png) |
| 35 mac-shortcuts-full<br>Partial<br>Rune scene | ![Mac mac-shortcuts-full](../mac-ui/screens/mac-shortcuts-full.png) | ![Windows mac-shortcuts-full](screens/mac-shortcuts-full.png) |
| 36 mac-shortcuts<br>Partial<br>Rune scene | ![Mac mac-shortcuts](../mac-ui/screens/mac-shortcuts.png) | ![Windows mac-shortcuts](screens/mac-shortcuts.png) |
| 37 mac-sidebar-search<br>Partial<br>WPF fixture | ![Mac mac-sidebar-search](../mac-ui/screens/mac-sidebar-search.png) | ![Windows mac-sidebar-search](screens/mac-sidebar-search.png) |
| 38 mac-voice-filter-full<br>Platform-specific<br>No Windows capture | ![Mac mac-voice-filter-full](../mac-ui/screens/mac-voice-filter-full.png) | No equivalent capture |
| 39 mac-voice-filter<br>Platform-specific<br>No Windows capture | ![Mac mac-voice-filter](../mac-ui/screens/mac-voice-filter.png) | No equivalent capture |
| 40 meetings-calls<br>Partial<br>Rune scene | ![Mac meetings-calls](../mac-ui/screens/meetings-calls.png) | ![Windows meetings-calls](screens/meetings-calls.png) |
| 41 meetings-chapters<br>Partial<br>Rune scene | ![Mac meetings-chapters](../mac-ui/screens/meetings-chapters.png) | ![Windows meetings-chapters](screens/meetings-chapters.png) |
| 42 meetings-empty<br>Partial<br>Live window | ![Mac meetings-empty](../mac-ui/screens/meetings-empty.png) | ![Windows meetings-empty](screens/meetings-empty.jpg) |
| 43 meetings-off<br>Partial<br>Rune scene | ![Mac meetings-off](../mac-ui/screens/meetings-off.png) | ![Windows meetings-off](screens/meetings-off.png) |
| 44 meetings-recording<br>Partial<br>Rune scene | ![Mac meetings-recording](../mac-ui/screens/meetings-recording.png) | ![Windows meetings-recording](screens/meetings-recording.png) |
| 45 meetings-settings-full<br>Partial<br>Rune scene | ![Mac meetings-settings-full](../mac-ui/screens/meetings-settings-full.png) | ![Windows meetings-settings-full](screens/meetings-settings-full.png) |
| 46 meetings-settings<br>Partial<br>Rune scene | ![Mac meetings-settings](../mac-ui/screens/meetings-settings.png) | ![Windows meetings-settings](screens/meetings-settings.png) |
| 47 meetings<br>Partial<br>Rune scene | ![Mac meetings](../mac-ui/screens/meetings.png) | ![Windows meetings](screens/meetings.png) |
| 48 accuracy<br>Partial<br>WPF fixture | ![Mac accuracy](../mac-ui/workspace/accuracy.png) | ![Windows accuracy](workspace/accuracy.png) |
| 49 active<br>Partial<br>WPF fixture | ![Mac active](../mac-ui/workspace/active.png) | ![Windows active](workspace/active.png) |
| 50 ask-grill<br>Partial<br>WPF fixture | ![Mac ask-grill](../mac-ui/workspace/ask-grill.png) | ![Windows ask-grill](workspace/ask-grill.png) |
| 51 ask-project<br>Partial<br>WPF fixture | ![Mac ask-project](../mac-ui/workspace/ask-project.png) | ![Windows ask-project](workspace/ask-project.png) |
| 52 ask-reply<br>Partial<br>WPF fixture | ![Mac ask-reply](../mac-ui/workspace/ask-reply.png) | ![Windows ask-reply](workspace/ask-reply.png) |
| 53 ask<br>Partial<br>WPF fixture | ![Mac ask](../mac-ui/workspace/ask.png) | ![Windows ask](workspace/ask.png) |
| 54 buttons<br>Partial<br>WPF fixture | ![Mac buttons](../mac-ui/workspace/buttons.png) | ![Windows buttons](workspace/buttons.png) |
| 55 composer<br>Partial<br>WPF fixture | ![Mac composer](../mac-ui/workspace/composer.png) | ![Windows composer](workspace/composer.png) |
| 56 computer<br>Partial<br>WPF fixture | ![Mac computer](../mac-ui/workspace/computer.png) | ![Windows computer](workspace/computer.png) |
| 57 controls<br>Partial<br>WPF fixture | ![Mac controls](../mac-ui/workspace/controls.png) | ![Windows controls](workspace/controls.png) |
| 58 conversations<br>Partial<br>WPF fixture | ![Mac conversations](../mac-ui/workspace/conversations.png) | ![Windows conversations](workspace/conversations.png) |
| 59 editor<br>Partial<br>WPF fixture | ![Mac editor](../mac-ui/workspace/editor.png) | ![Windows editor](workspace/editor.png) |
| 60 history<br>Partial<br>WPF + helper | ![Mac history](../mac-ui/workspace/history.png) | ![Windows history](workspace/history.png) |
| 61 listening<br>Partial<br>WPF fixture | ![Mac listening](../mac-ui/workspace/listening.png) | ![Windows listening](workspace/listening.png) |
| 62 permissions<br>Partial<br>WPF fixture | ![Mac permissions](../mac-ui/workspace/permissions.png) | ![Windows permissions](workspace/permissions.png) |
| 63 practice<br>Partial<br>WPF fixture | ![Mac practice](../mac-ui/workspace/practice.png) | ![Windows practice](workspace/practice.png) |
| 64 provider<br>Partial<br>WPF fixture | ![Mac provider](../mac-ui/workspace/provider.png) | ![Windows provider](workspace/provider.png) |
| 65 reply-voice<br>Partial<br>WPF fixture | ![Mac reply-voice](../mac-ui/workspace/reply-voice.png) | ![Windows reply-voice](workspace/reply-voice.png) |
| 66 setup<br>Partial<br>WPF fixture | ![Mac setup](../mac-ui/workspace/setup.png) | ![Windows setup](workspace/setup.png) |
| 67 sync-conflict<br>Partial<br>WPF fixture | ![Mac sync-conflict](../mac-ui/workspace/sync-conflict.png) | ![Windows sync-conflict](workspace/sync-conflict.png) |
| 68 sync-linked<br>Partial<br>WPF fixture | ![Mac sync-linked](../mac-ui/workspace/sync-linked.png) | ![Windows sync-linked](workspace/sync-linked.png) |
| 69 sync<br>Partial<br>WPF fixture | ![Mac sync](../mac-ui/workspace/sync.png) | ![Windows sync](workspace/sync.png) |
| 70 system-voice<br>Partial<br>WPF fixture | ![Mac system-voice](../mac-ui/workspace/system-voice.png) | ![Windows system-voice](workspace/system-voice.png) |
| 71 tools<br>Partial<br>WPF fixture | ![Mac tools](../mac-ui/workspace/tools.png) | ![Windows tools](workspace/tools.png) |
| 72 watches<br>Missing<br>No Windows capture | ![Mac watches](../mac-ui/workspace/watches.png) | No equivalent capture |
