#!/bin/bash
# Build the integrated desktop from pinned sources. No installed Hex is used.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=15.0
out="${CARGO_TARGET_DIR:-target}"
practice_flags=(-swift-version 5 -parse-as-library -O)
if [[ ${FLOW_COMPUTER_PLANS:-0} == 1 ]]; then
    practice_flags+=(-D FLOW_COMPUTER_PLANS)
    cargo build --locked --release --features computer-plans
else
    cargo build --locked --release
fi
out=$(cd "$out" && pwd -P)
work=$(mktemp -d "$out/desktop.XXXXXXXX")
trap 'rm -r "$work"' EXIT
app="$work/Flow Voice.app"
bin="$app/Contents/MacOS"
practice="$app/Contents/Helpers/Flow Practice.app"
mkdir -p "$practice/Contents/MacOS" "$bin" "$app/Contents/Resources" "$work/Flow.iconset"
cp desktop/Practice/Info.plist "$practice/Contents/Info.plist"
cp desktop/Info.plist "$app/Contents/Info.plist"
cp "$out/release/flow" "$bin/flow"
# Exercise the real signer before the longer integrated build. The full
# signing pass still verifies every component and the previous app.
previous=("$out/Flow Voice.app" "$HOME/Applications/Flow Voice.app")
/usr/bin/python3 desktop/sign.py --check-cli "$app" "${previous[@]}"
cp "$out/release/flow-control" "$bin/flow-control"
swiftc "${practice_flags[@]}" desktop/Practice/Practice.swift -o "$practice/Contents/MacOS/FlowPractice"
stage=$work/engine
integration/stage.sh "$stage"
integration/build.sh "$stage" "$out/engine"
cp "$out/engine/release/hex" "$bin/FlowVoice"
cp "$out/engine/release/scrawl-helper" "$bin/scrawl-helper"
cp "$stage/LICENSE" "$app/Contents/Resources/Hex-LICENSE"
cp "$stage/THIRD_PARTY_NOTICES.md" integration/source.lock "$app/Contents/Resources/"
mkdir "$app/Contents/Resources/Kanti"
cp desktop/kanti/{LICENSE,NOTICE,CMUDICT-LICENSE} "$app/Contents/Resources/Kanti/"
HEX_SKIP_INSTALL_SCRIPT=1 HEX_CODESIGN_IDENTITY= HEX_TEAM_ID= \
    bash "$stage/scripts/build-hex-microphone-driver.sh" "$app/Contents/Library"
# Render the original Flow mark from its vector source at every macOS scale.
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        px=$((size * scale))
        suffix=""
        if [[ $scale == 2 ]]; then suffix="@2x"; fi
        sips -s format png -z "$px" "$px" desktop/Flow.svg \
            --out "$work/Flow.iconset/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$work/Flow.iconset" -o "$app/Contents/Resources/Flow.icns"
/usr/bin/python3 desktop/sign.py "$app" "${previous[@]}"
desktop/tests/bundle.sh "$app"
if [[ -e "$out/Flow Voice.app" ]]; then
    mv "$out/Flow Voice.app" "$work/previous.app"
fi
mv "$app" "$out/"
echo "Built $out/Flow Voice.app"
