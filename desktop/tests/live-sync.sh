#!/bin/bash
# Three live isolated engine profiles. No personal file, Google login or Drive request.
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=$(cd "${CARGO_TARGET_DIR:-target}/Flow Voice.app/Contents/MacOS" && pwd -P)
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-sync-live.XXXXXXXX")
pids=()
cleanup() {
    for pid in "${pids[@]:-}"; do
        if [[ -n $pid ]] && kill -0 "$pid" 2>/dev/null; then
            kill -TERM "$pid" || true
            wait "$pid" || true
        fi
    done
    rm -r "$work"
}
trap cleanup EXIT
ulimit -c 0
swiftc -swift-version 5 -parse-as-library desktop/Settings{Store,Drive,Sync}.swift desktop/FlowMetrics.swift desktop/tests/SyncIntegration.swift -o "$work/test"
export HEX_NO_AUDIO=1 HEX_AUDIO_FIXTURE="$work/voice.wav"
say -o "$work/input.aiff" "Test."
afconvert -f WAVE -d LEI16@16000 -c 1 "$work/input.aiff" "$work/voice.wav"
export HEX_APPLICATION_SUPPORT_DIR="$work/unused"
for side in first second restored; do
    export FLOW_ENGINE_DIR="$work/$side" FLOW_DATA_DIR="$work/$side-data"
    mkdir -p "$FLOW_ENGINE_DIR"
    touch "$FLOW_ENGINE_DIR/onboarding-complete"
    if [[ $side = first ]]; then
        echo '{"Jira":"Build an issue"}' >"$FLOW_ENGINE_DIR/transform-prompts.json"
        echo '{"ui_language":"en","labs.keyboard_shortcuts":true,"labs.faster_live_text":true,"labs.modes_editor":true,"labs.dictation_style":true,"labs.dictation_style_choice":"notes","dictation_processing.modes":[{"name":"Chat","applications":["Flow Practice"],"flow_style":"casual","vocabulary":["word"],"replacements":[{"matched_phrase":"see el eye","output":"CLI"}],"transformations":["lowercase"]}]}' > "$work/input.json"
    else
        echo '{"labs.keep_recordings":false,"labs.keyboard_shortcuts":false,"labs.faster_live_text":false}' > "$work/input.json"
    fi
    "$bin/FlowVoice" settings apply "$work/input.json" --json >/dev/null
    "$bin/FlowVoice" app --hidden --no-shortcuts > "$work/$side.log" 2>&1 &
    pid=$!
    pids+=("$pid")
    for attempt in {1..70};do
        if [[ -e "$FLOW_ENGINE_DIR/local-api.json" ]] && "$bin/FlowVoice" status --json | /usr/bin/python3 -c 'import json,sys;assert json.load(sys.stdin).get("pid")==int(sys.argv[1])' "$pid";then break;fi
        sleep .2
    done
    test "$attempt" != 70
done
"$work/test" "$bin/FlowVoice" "$work/first" "$work/second" "$work/restored"
for side in first second restored; do
    test ! -e "$work/$side/history.json"
done
