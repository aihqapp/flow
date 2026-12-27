#!/bin/bash
# Opt-in AX test. This already-linked fixture has no client or
# credentials. Google and Keychain are never contacted.
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=$(cd "${CARGO_TARGET_DIR:-target}/Flow Voice.app/Contents/MacOS" && pwd -P)
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-setup-live.XXXXXXXX")
cleanup() {
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        kill -TERM "$pid" || true
        wait "$pid" || true
    fi
    rm -r "$work"
}
pid=''
trap cleanup EXIT
export FLOW_ENGINE_DIR="$work/engine" FLOW_DATA_DIR="$work/data"
export HEX_APPLICATION_SUPPORT_DIR="$work/forbidden" FLOW_ENGINE_PATH="$work/missing"
export HEX_NO_AUDIO=1 HEX_AUDIO_FIXTURE="$work/voice.wav"
ulimit -c 0
swiftc -parse-as-library desktop/tests/LivePanes.swift -o "$work/test"
export CODEX_HOME="$work/codex"
mkdir -p "$FLOW_ENGINE_DIR" "$CODEX_HOME" "$work/home"
touch "$FLOW_ENGINE_DIR/onboarding-complete"
echo '{"client":"offline-fixture","user":"offline-fixture"}' > "$FLOW_ENGINE_DIR/sync-account.json"
unset CODEX_API_KEY OPENAI_API_KEY
say -o "$work/input.aiff" "Test."
afconvert -f WAVE -d LEI16@16000 -c 1 "$work/input.aiff" "$work/voice.wav"
export HOME="$work/home" CFFIXED_USER_HOME="$work/home"
"$bin/FlowVoice" app --hidden --no-shortcuts > "$work/desktop.log" 2>&1 &
pid=$!
for attempt in {1..80}; do
    if [[ -e "$FLOW_ENGINE_DIR/local-api.json" ]] && "$bin/FlowVoice" status --json |
        /usr/bin/python3 -c 'import json,sys;assert json.load(sys.stdin)["pid"]==int(sys.argv[1])' "$pid";then break;fi
    sleep .25
done
test "$attempt" != 80
for target in done labs.local_ocr labs.keep_recordings ask computer meetings model; do
    echo "Checking setup · $target"
    sleep 0.35
    "$bin/FlowVoice" window show settings --json >/dev/null
    if [[ "$target" == done ]]; then
        "$work/test" "$pid" --setup
    else
        "$work/test" "$pid" --setup "$target"
    fi
done
"$bin/FlowVoice" settings list --json | /usr/bin/python3 -c '
import sys,json
fields = {i["key"]:i["value"] for i in json.load(sys.stdin)["settings"]}
assert fields["labs.local_ocr"] is False and fields["labs.keep_recordings"] is True
assert fields["meetings.enabled"] is False'
# No dictation is requested by this test, even if the user dictates elsewhere.
test ! -e "$FLOW_ENGINE_DIR/history.json"
echo "Setup navigation preserved local choices and created no dictations."
