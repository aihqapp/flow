#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-tests.XXXXXXXX")
trap 'rm -r "$work"' EXIT
swiftc -swift-version 5 -parse-as-library desktop/MacSetup.swift desktop/tests/MacSetupTest.swift -o "$work/setup"
"$work/setup"
swiftc -swift-version 5 -parse-as-library desktop/Settings{Drive,Sync}.swift desktop/tests/SettingsBackupTest.swift -o "$work/preferences"
"$work/preferences"
swiftc -swift-version 5 -parse-as-library desktop/Settings{Drive,Sync}.swift desktop/tests/SettingsSyncTest.swift -o "$work/sync"
"$work/sync"
metrics=(desktop/Settings{Store,Drive,Sync}.swift desktop/FlowMetrics.swift)
swiftc -swift-version 5 -parse-as-library "${metrics[@]}" desktop/GoogleAvatar.swift desktop/tests/GoogleAvatarTest.swift -o "$work/avatar"
"$work/avatar"
swiftc -swift-version 5 -parse-as-library "${metrics[@]}" desktop/tests/FlowMetricsTest.swift -o "$work/metrics"
"$work/metrics"
swiftc -swift-version 5 -parse-as-library "${metrics[@]}" desktop/{Bridge,VoiceAccuracy}.swift desktop/tests/VoiceAccuracyTests.swift -o "$work/accuracy"
"$work/accuracy"
swiftc -swift-version 5 -parse-as-library desktop/{Design,AskMarkdown}.swift desktop/tests/AskMarkdownTests.swift -o "$work/ask-markdown"
"$work/ask-markdown"
swiftc -swift-version 5 -parse-as-library desktop/Bridge.swift desktop/tests/BridgeTests.swift -o "$work/bridge-tests"
"$work/bridge-tests"
swiftc -swift-version 5 -parse-as-library desktop/DictationPin.swift desktop/tests/PinReadbackTests.swift -o "$work/pin-readback"
"$work/pin-readback"
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,AIProvider,Targets,FlowTask,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,VoiceModel}.swift desktop/tests/{AskSpeakerTests,GrillTests,VoiceReplyTests,HandsFreeTests,VoiceModelTests}.swift -o "$work/model-tests"
"$work/model-tests"
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,AIProvider,Targets,FlowTask,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,VoiceModel,ContinuousListener}.swift desktop/tests/ListenTests.swift -o "$work/listen-tests"
"$work/listen-tests"
cargo build --locked --bin flow
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,TaskHistory}.swift desktop/tests/TaskHistoryTests.swift -o "$work/history-tests"
out=$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd -P)
"$work/history-tests" "$out/flow"

# Native slot ownership, pane switches and window close with an isolated profile.
swiftc -swift-version 5 -parse-as-library desktop/*.swift desktop/tests/WindowTest.swift -o "$work/window-test"
mkdir "$work/home"
HOME="$work/home" CFFIXED_USER_HOME="$work/home" "$work/window-test"
