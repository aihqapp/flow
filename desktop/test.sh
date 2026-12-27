#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-tests.XXXXXXXX")
trap 'rm -r "$work"' EXIT
swiftc -swift-version 5 -parse-as-library desktop/Bridge.swift desktop/tests/BridgeTests.swift -o "$work/bridge-tests"
"$work/bridge-tests"
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,Targets,FlowTask,VoiceModel}.swift desktop/tests/VoiceModelTests.swift -o "$work/model-tests"
"$work/model-tests"
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,Targets,FlowTask,VoiceModel,ContinuousListener}.swift desktop/tests/ListenTests.swift -o "$work/listen-tests"
"$work/listen-tests"
cargo build --locked --bin flow
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,TaskHistory}.swift desktop/tests/TaskHistoryTests.swift -o "$work/history-tests"
out=$(cd "${CARGO_TARGET_DIR:-target}/debug" && pwd -P)
"$work/history-tests" "$out/flow"
