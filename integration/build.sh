#!/bin/bash
# Rune owns the event loop. Link the Flow workspace into that same executable.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$1
export CARGO_TARGET_DIR=$2
export MACOSX_DEPLOYMENT_TARGET=15.0 HEX_LOCAL_BUILD=1
unset HEX_TEST_BUILD HEX_VERSION HEX_BUILD_CHANNEL
HEX_COMMIT=$(sed -n 's/^commit=//p' integration/source.lock)
export HEX_COMMIT SCRAWL_HELPER_PLIST="$stage/packaging/macos/scrawl-helper-Info.plist"
# The sidebar identifies the installed app. The engine keeps its upstream version.
FLOW_VERSION=$(plutil -extract CFBundleShortVersionString raw desktop/Info.plist)
export FLOW_VERSION
obj="$stage/FlowWorkspace.o"
desktop/kanti/build.sh "$stage"
flags=(-D FLOW_VOICE_INPUT)
if [[ ${FLOW_COMPUTER_PLANS:-0} == 1 ]]; then flags+=(-D FLOW_COMPUTER_PLANS); fi
swiftc -swift-version 5 -parse-as-library -O -whole-module-optimization \
    "${flags[@]}" -import-objc-header desktop/SpeechBridge.h -emit-object -module-name FlowWorkspace desktop/*.swift -o "$obj"
cd "$stage"
# Swift's generated autolink directives resolve against the active toolchain.
swift_lib=$(cd "$(dirname "$(xcrun --find swiftc)")/../lib/swift/macosx" && pwd -P)
link=(-C "link-arg=$obj" -C "link-arg=$stage/libkanti.a" -L "native=$swift_lib")
if [[ ${3:-} == --test ]]; then
    cargo rustc --locked --profile test --bin hex --message-format=json-render-diagnostics -- "${link[@]}" |
        python3 -c '
import json, sys
bins = [m["executable"] for m in map(json.loads, sys.stdin)
        if m.get("reason") == "compiler-artifact" and m.get("executable")
        and m["target"]["name"] == "hex" and m["profile"]["test"]]
if len(bins) != 1:
    sys.exit("Expected a single desktop test executable")
print(bins[0])
'
else
    cargo rustc --locked --release --bin hex -- "${link[@]}"
fi
