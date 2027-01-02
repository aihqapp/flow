#!/bin/bash
# Apply only the Flow integration to a disposable, verified source tree.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
integration/source.sh verify
dest=$1
[[ ! -e "$dest" ]] || { echo "Staging requires a new directory" >&2; exit 1; }
cp -R upstream/hex "$dest"
cd "$dest"
# Avoid finding the outer Flow working tree when staging below target/.
export GIT_CEILING_DIRECTORIES="$(dirname "$(pwd -P)")"
git apply --whitespace=error "$root/integration/identity.patch" "$root/integration/desktop.patch" "$root/integration/workspace.patch"
cp "$root/src/hex/profile.rs" src/flow_profile.rs
# Give the optional Core Audio plug-in its own location, factory and UIDs.
# Never target an existing Hex driver, even for an explicit uninstall.
sed -i '' -e 's/anomaly\.hex\.microphone/app.aihq.flow.voice.microphone/g' \
    -e 's/HexMicrophone\.driver/FlowMicrophone.driver/g' \
    -e 's/Hex Microphone/Flow Microphone/g' \
    -e 's/A85E9410-37A1-4F2A-9B0D-7C8E2F4A19B3/26DE0C4F-B072-428E-8512-B81EC741C4BD/g' \
    -e 's%Caches/hex-mic%Caches/flow-mic%g' \
    macos/HexMicrophoneDriver/{Info.plist,HexMicrophoneDriver.c} \
    scripts/build-hex-microphone-driver.sh src/audio/hex_microphone.rs
# Command Line Tools expose the SDK but omit the FoundationModels macro plug-in.
# Use the same availability fallback as an older SDK in this development setup.
if ! xcrun --find actool >/dev/null 2>&1; then
    echo "Command Line Tools build without Apple Intelligence" >&2
    sed -i '' 's/#if canImport(FoundationModels)/#if false/g' src/apple_intelligence.swift
fi
# Scope display copy to the desktop UI and its translation tables. Keep
# protocol names, config keys, file extensions and the engine version intact.
# Lab cards use their English summaries as translation keys. Keep their
# test-only catalogue in sync with the same display copy in staging.
find src/rune_ui src/desktop/i18n src/macos_rune src/labs/card.rs site/src/labs.json \
    \( -name '*.rs' -o -name 'labs.json' \) -print0 |
    xargs -0 perl -pi -e 'if (/"/ && !m{^\s*//|https?://|/Applications/}) { s/\bHex Microphone\b/Flow Microphone/g; s/\bHex\b/Flow Voice/g; }'
# Match the two built-in command summaries already changed by workspace.patch.
perl -pi -e '
    s/hex dictation start --mic <name> records/The built-in dictation start --mic <name> command records/g;
    s/Adds hex meetings import,/Adds the built-in meetings import command,/g;
    s/\bhex (dictation start --mic|meetings import)\b/FlowVoice $1/g;
' src/desktop/i18n/{dictation_mic,meeting_import_cli}.rs site/src/labs.json
# Flow owns these native destinations. Add them after brand substitution
# to preserve visible upstream attribution.
cp "$root/integration/flow_panes.rs" src/rune_ui/flow_panes.rs
cp "$root/integration/flow_writing.rs" "$root/integration/flow_prompts.rs" src/rune_ui/
cp "$root/integration/flow_pin.rs" src/flow_pin.rs
# Keep the upstream HUD and speech pipeline. The patch targets the staged
# Flow copy after the existing app identity and workspace changes.
git apply --whitespace=error "$root/integration/recording.patch" "$root/integration/sync.patch" "$root/integration/shortcuts.patch"
cp "$root/integration/flow_home.rs" src/rune_ui/flow_home.rs
git apply --whitespace=error "$root/integration/home.patch"
git apply --whitespace=error "$root/integration/pin-history.patch"
git apply --whitespace=error "$root/integration/pin-hover.patch"
git apply --whitespace=error "$root/integration/return-to-app.patch"
cp "$root/integration/flow_annotate.rs" src/rune_ui/screenshot_thumbnail/editor/flow_annotate.rs
git apply --whitespace=error "$root/integration/annotate.patch"
git apply --whitespace=error "$root/integration/annotate-capsule.patch"
# Keep the upstream search examples searchable by "hex". Match the
# Flow-branded permission copy, names of new exports and provider picker.
git apply --whitespace=error "$root/integration/annotate-compat.patch"
sed -i '' 's/Hex Screenshot/Flow Voice Screenshot/g' src/screenshots/save.rs
cp "$root"/integration/golden/capture-capsule-*.png tests/golden/
# Compact Flow navigation sits on top of the final pane list.
git apply --whitespace=error "$root/integration/sidebar-lab.patch" "$root/integration/sidebar.patch"
git apply --whitespace=error "$root/integration/sidebar-tests.patch"
# Home shares the existing History worker and the signed desktop sync bridge.
cp "$root/integration/flow_metrics.rs" src/
cp "$root/integration/flow_accuracy.rs" src/rune_ui/
git apply --whitespace=error "$root/integration/metrics.patch" "$root/integration/accuracy-lab.patch"
cp "$root/integration/flow_writing_styles.rs" src/rune_ui/
git apply --whitespace=error "$root/integration/writing-cards.patch"
git apply --whitespace=error "$root/integration/output-preview.patch"
# The host and bundled helper share the approved CLI definitions and local preference.
cp "$root/src/provider.rs" src/
git apply --whitespace=error "$root/integration/provider.patch"
cp "$root/integration/flow_cli_routes.rs" src/
git apply --whitespace=error "$root/integration/cli-routes.patch"
# Shared panel controls and the General provider row reuse native settings.
cp "$root/integration/flow_header.rs" src/rune_ui/
git apply --whitespace=error "$root/integration/header.patch"
# Continuous dictation shares the local engine, Live text and the Pin bridge.
git apply --whitespace=error "$root/integration/continuous-lab.patch" "$root/integration/continuous.patch"
cp "$root/integration/flow_continuous.rs" src/dictation/continuous.rs
# The installed helper marks only automatic microphone turns following playback.
git apply --whitespace=error "$root/integration/voice-chat.patch"
cp "$root/integration/flow_voice_chat.rs" src/dictation/voice_chat.rs
git apply --whitespace=error "$root/integration/grill-me.patch"
git apply --whitespace=error "$root/integration/hands-free.patch"
git apply --whitespace=error "$root/integration/vad.patch"
mkdir -p src/transcription/speech_detector
cp "$root/integration/flow_vad.rs" src/transcription/speech_detector/
# Pin and Lock are recording controls independent of the Liquid Glass style.
git apply --whitespace=error "$root/integration/default-pin.patch"
# Opt-in recovery for ordinary English Parakeet dictation.
git apply --whitespace=error "$root/integration/recovery-lab.patch" "$root/integration/recovery.patch"
cp "$root/integration/flow_recovery.rs" src/dictation/
