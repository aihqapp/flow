# Native workspace and sheets

Pair these views with the [main window and sidebar](../README.md). The Mac app mounts Ask and Computer Use in the same content slot. Switching panes keeps the surrounding navigation in place. The workspace captures show that slot at 760 × 660 points in light appearance. Position the header at the top and the composer at the bottom as the window grows. Keep the middle content scrollable.

These PNGs show native AppKit and SwiftUI views rendered offscreen from Flow source with synthetic data. The sample project, AI reply, accounts, provider availability and hardware permissions are fixtures. Window borders, menu shadows and the desktop are excluded. Compare spacing in logical units at equivalent display scaling. Use Windows permission flows, controls and installed voices where the platform differs.

## Ask

| State | Compare |
| --- | --- |
| [Choose project](ask.png) | Empty state, waveform, trust notice and disabled send action |
| [Project selected](ask-project.png) | Header actions, suggested questions and composer |
| [Answer](ask-reply.png) | Turn navigation, question bubble, formatted response and read-aloud controls |
| [Conversations](conversations.png) | Search, saved items and voice status in the header popover |
| [Grill me](ask-grill.png) | Optional Lab toolbar and prompt |

## Computer Use

| State | Compare |
| --- | --- |
| [Start on desktop](computer.png) · [Session active](active.png) | Centered mark, instructions and session buttons |
| [Task tools](tools.png) · [Reviewed editor](editor.png) | Scrollable popover, target picker and review action |
| [Button commands](buttons.png) · [Permissions](permissions.png) | Missing controller access and setup sheet |
| [Floating composer](composer.png) · [Listening](listening.png) | Expanded and compact overlays, draggable mark and stop square. The surrounding gray is a neutral backdrop. |
| [Window controls](controls.png) · [Watches](watches.png) | Selection list and empty state |
| [Task history](history.png) · [Flow Practice](practice.png) | Retention controls and separate practice window |

## Settings and account

| State | Compare |
| --- | --- |
| [AI provider](provider.png) | Provider rows, availability and selected model |
| [System voice](system-voice.png) · [Kanti](reply-voice.png) | Voice picker, preview and explicit save |
| [Voice accuracy](accuracy.png) | Script, sentence progress and recording controls |
| [Signed out](sync.png) · [Signed in](sync-linked.png) · [Conflicts](sync-conflict.png) | Account, setup checklist and resolution actions |
| [Setup checklist](setup.png) | Taller view of the scrollable setup section |

The captures cover representative states. They do not exercise live accounts, provider calls, microphone input, app control or permission prompts.
