#!/bin/bash
# Opt-in signed upgrade check. Only a temporary, shortcut-free profile is used.
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=$(cd "${CARGO_TARGET_DIR:-target}/Flow Voice.app/Contents/MacOS" && pwd -P)
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-home.XXXXXXXX")
pid=''
cleanup() {
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
        kill -TERM "$pid" || true
        wait "$pid" || true
    fi
    rm -r "$work"
}
trap cleanup EXIT
export FLOW_ENGINE_DIR="$work/engine" FLOW_DATA_DIR="$work/data"
export HEX_NO_AUDIO=1 HEX_AUDIO_FIXTURE="$work/voice.wav"
mkdir "$FLOW_ENGINE_DIR"
touch "$FLOW_ENGINE_DIR/onboarding-complete"
python3 - <<'PY'
import datetime, json, os, pathlib, time, wave
folder = pathlib.Path(os.environ["FLOW_ENGINE_DIR"])
with wave.open(os.environ["HEX_AUDIO_FIXTURE"], "wb") as wav:
    wav.setparams((1, 2, 16000, 0, "NONE", "NONE"))
    wav.writeframes(bytes(32000))
today = (datetime.date.today() - datetime.date(1970, 1, 1)).days
row = dict(kind="dictation", raw_text="one two", final_text="one two", audio_ms=500,
           timestamp_ms=int(time.time() * 1000))
entries = [dict(row, id=1), dict(row, id=2, cancelled=True)]
(folder / "history.json").write_text(json.dumps(dict(version=1, next_id=3, entries=entries)))
days = [dict(day=today-20, words=10, dictations=2, audio_ms=1000),
        dict(day=today, words=4, dictations=2, audio_ms=1000)]
(folder / "usage.json").write_text(json.dumps(dict(version=1, days=days)))
PY
start() {
    "$bin/FlowVoice" app --hidden --no-shortcuts >"$work/app.log" 2>&1 &
    pid=$!
    for attempt in {1..80}; do
        if [[ -f "$FLOW_ENGINE_DIR/local-api.json" ]] &&
           "$bin/FlowVoice" status --json | python3 -c 'import sys,json; assert json.load(sys.stdin)["pid"] == int(sys.argv[1])' "$pid"; then
            return
        fi
        sleep .2
    done
    exit 1
}
stop() {
    "$bin/FlowVoice" quit >/dev/null
    wait "$pid"
    pid=''
}
check() {
    python3 - <<'PY'
import json, os, pathlib
path = pathlib.Path(os.environ["FLOW_ENGINE_DIR"]) / "flow-metrics.json"
assert path.stat().st_mode & 0o077 == 0
content = path.read_text()
assert "one two" not in content
device = json.loads(content)["ledgers"]["local"]
seed = device["imported"]
assert seed["total"] == dict(words=12, dictations=3, audioMs=1500)
assert seed["today"] == dict(words=2, dictations=1, audioMs=500)
assert device["local"]["total"]["dictations"] == 0
PY
}
printf '%s\n' '{"labs.history_stats":true,"history_retention":"off"}' |
    "$bin/FlowVoice" settings apply - --json >/dev/null
start
test ! -f "$FLOW_ENGINE_DIR/flow-metrics.json"
"$bin/FlowVoice" settings set history_retention week >/dev/null
for attempt in {1..40}; do
    if [[ -e "$FLOW_ENGINE_DIR/flow-metrics.json" ]]; then break; fi
    sleep .1
done
check
"$bin/FlowVoice" history clear --yes >/dev/null
stop
start
check
stop
echo "History restored after opt-in. Retained and older Labs totals survived clearing and restart."
