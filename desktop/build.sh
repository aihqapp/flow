#!/bin/bash
# The controller is built from this checkout and ships inside the signed bundle.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
out="${CARGO_TARGET_DIR:-target}"
cargo build --locked --release
work=$(mktemp -d "$out/desktop.XXXXXXXX")
trap 'rm -r "$work"' EXIT
app="$work/Flow Voice.app"
bin="$app/Contents/MacOS"
practice="$app/Contents/Helpers/Flow Practice.app"
mkdir -p "$practice/Contents/MacOS" "$bin" "$app/Contents/Resources" "$work/Flow.iconset"
cp desktop/Practice/Info.plist "$practice/Contents/Info.plist"
cp desktop/Info.plist "$app/Contents/Info.plist"
cp "$out/release/flow" "$bin/flow"
cp "$out/release/flow-control" "$bin/flow-control"
swiftc -swift-version 5 -parse-as-library -O desktop/Practice/Practice.swift -o "$practice/Contents/MacOS/FlowPractice"
swiftc -swift-version 5 -parse-as-library -O desktop/*.swift -o "$bin/FlowVoice"
swiftc -swift-version 5 -parse-as-library desktop/Design.swift desktop/tools/Icon.swift -o "$work/icon"
"$work/icon" "$work/Flow.iconset"
iconutil -c icns "$work/Flow.iconset" -o "$app/Contents/Resources/Flow.icns"
codesign --force --sign - --identifier app.aihq.flow.control "$bin/flow-control"
codesign --force --sign - "$bin/flow"
codesign --force --sign - "$practice"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
if [[ -e "$out/Flow Voice.app" ]]; then
    mv "$out/Flow Voice.app" "$work/previous.app"
fi
mv "$app" "$out/"
echo "Built $out/Flow Voice.app"
