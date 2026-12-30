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
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,AIProvider,Targets,FlowTask,TaskPlan,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,VoiceModel}.swift desktop/tests/{AskSpeakerTests,GrillTests,VoiceReplyTests,HandsFreeTests,VoiceModelTests}.swift -o "$work/model-tests"
"$work/model-tests"
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,AIProvider,Targets,FlowTask,TaskPlan,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,VoiceModel,ContinuousListener}.swift desktop/tests/ListenTests.swift -o "$work/listen-tests"
"$work/listen-tests"
swiftc -D FLOW_COMPUTER_PLANS -swift-version 5 -parse-as-library desktop/{Bridge,AIProvider,Targets,FlowTask,TaskPlan,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,ComputerSpeech,VoiceModel,ContinuousListener}.swift desktop/tests/TaskPlanTests.swift -o "$work/plan-tests"
swiftc -D FLOW_COMPUTER_PLANS -swift-version 5 -parse-as-library desktop/{Bridge,AIProvider,Targets,FlowTask,TaskPlan,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,ComputerSpeech,VoiceModel,ContinuousListener}.swift desktop/tests/ComputerSpeechTests.swift -o "$work/computer-speech-tests"
"$work/computer-speech-tests"
mkdir "$work/plan-home"
HOME="$work/plan-home" CFFIXED_USER_HOME="$work/plan-home" "$work/plan-tests"
if [[ ${FLOW_COMPUTER_PLANS:-0} == 1 ]]; then
    cargo build --locked --bin flow --features computer-plans
else
    cargo build --locked --bin flow
fi
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,TaskHistory}.swift desktop/tests/TaskHistoryTests.swift -o "$work/history-tests"
out=$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd -P)
"$work/history-tests" "$out/flow"

window_flags=(-swift-version 5 -parse-as-library)
if [[ ${FLOW_COMPUTER_PLANS:-0} == 1 ]]; then
    window_flags+=(-D FLOW_COMPUTER_PLANS)
    swiftc "${window_flags[@]}" desktop/{Bridge,TaskPlan}.swift desktop/tests/PlanBridgeTests.swift -o "$work/plan-bridge"
    swiftc "${window_flags[@]}" -whole-module-optimization desktop/*.swift desktop/tests/ComputerPanelTests.swift -o "$work/panel-tests"
    mkdir "$work/panel-home"
    HOME="$work/panel-home" CFFIXED_USER_HOME="$work/panel-home" "$work/panel-tests"
    swiftc "${window_flags[@]}" -whole-module-optimization desktop/*.swift desktop/tests/ConversationMediaTests.swift -o "$work/media-tests"
    HOME="$work/panel-home" CFFIXED_USER_HOME="$work/panel-home" "$work/media-tests"
    mkdir "$work/bridge-home"
    cp scripts/plan-benchmark.py "$work/bridge-home/counter"
    chmod 700 "$work/bridge-home/counter"
    /usr/bin/env -i PATH=/usr/bin:/bin HOME="$work/bridge-home" CFFIXED_USER_HOME="$work/bridge-home" \
        FLOW_ENGINE_DIR="$work/bridge-home" ISOLATED_COUNTER=1 "$work/plan-bridge" "$out/flow"
fi

# Native slot ownership, pane switches and window close with an isolated profile.
swiftc "${window_flags[@]}" desktop/*.swift desktop/tests/WindowTest.swift -o "$work/window-test"
mkdir "$work/home"
HOME="$work/home" CFFIXED_USER_HOME="$work/home" "$work/window-test"
