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
cp desktop/runtime/FlowRuntime.py "$work/"
FLOW_TEST_DESKTOP="$work/model-tests" python3 -B desktop/runtime/test_runtime.py
