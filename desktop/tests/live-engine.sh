#!/bin/bash
# Opt-in. Starts a disposable desktop using an English model and a WAV as the
# microphone. Never copies a user's settings, recordings, auth or history.
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=$(cd "${CARGO_TARGET_DIR:-target}/Flow Voice.app/Contents/MacOS" && pwd -P)
models="${FLOW_TEST_MODELS:-$HOME/Library/Application Support/aihqapp/flow/engine/models}"
test -s "$models/parakeet-unified-en-0.6b-Q8_0.gguf" || {
    echo "Set FLOW_TEST_MODELS to a Parakeet Unified English model directory." >&2
    exit 1
}
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-engine.XXXXXXXX")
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
mkdir -p "$FLOW_ENGINE_DIR/models" "$work/meetings"
for file in "$models"/{parakeet-unified-en-0.6b-Q8_0,silero-vad-v6.2-F32}.gguf{,.verified.json} "$models/cleanup-v3"; do
    if [[ -e $file ]]; then cp -pR "$file" "$FLOW_ENGINE_DIR/models/"; fi
done
touch "$FLOW_ENGINE_DIR/onboarding-complete"
if [[ "${FLOW_TEST_PANES:-}" == 1 ]]; then
    swiftc -parse-as-library desktop/tests/LivePanes.swift -o "$work/panes"
fi
if [[ "${FLOW_TEST_BAR:-}" == 1 ]]; then
    swiftc -parse-as-library desktop/tests/LiveRecording.swift -o "$work/bar"
fi
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
if [[ "${FLOW_TEST_PANES:-}" == 1 ]]; then
    mkdir -p "$work/mock" "$work/no-auth"
    export CODEX_HOME="$work/no-auth" PATH="$work/mock:$PATH"
    unset CODEX_API_KEY OPENAI_API_KEY
    cat > "$work/mock/codex" <<'PROVIDER'
#!/bin/sh
set -eu
test "$1 $2" = "exec --ephemeral"
data=$(cat)
case "$data" in *"Summarize this draft"*"Fix voice input"*) ;; *) exit 3 ;; esac
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"text":"Reviewed fixture preview"}' > "$2"
PROVIDER
    chmod 700 "$work/mock/codex"
fi
say -v Samantha -o "$work/input.aiff" "Click the blue button."
afconvert -f WAVE -d LEI16@16000 -c 1 "$work/input.aiff" "$work/input.wav"
python3 - "$work/input.wav" <<'PY'
import os, sys, wave
with wave.open(sys.argv[1]) as src, wave.open(os.environ["HEX_AUDIO_FIXTURE"], "wb") as dst:
    dst.setparams(src.getparams())
    dst.writeframes(bytes(9600) + src.readframes(src.getnframes()) + bytes(44800))
PY
"$bin/FlowVoice" app --hidden --no-shortcuts > "$work/engine.log" 2>&1 &
pid=$!
python3 - "$bin" "$pid" "$work" <<'PY'
import json, os, pathlib, queue, subprocess, sys, threading, time

bin_dir, pid, work = pathlib.Path(sys.argv[1]), int(sys.argv[2]), pathlib.Path(sys.argv[3])
engine, flow = bin_dir / "FlowVoice", bin_dir / "flow"

def run(*args):
    return subprocess.check_output(args, text=True, timeout=45)

for _ in range(80):
    os.kill(pid, 0)
    if (work / "engine/local-api.json").exists():
        status = json.loads(run(engine, "status", "--json"))
        assert status["pid"] == pid
        if status["listener"]["running"] and status["permissions"]["ready"]:
            break
    time.sleep(.25)
else:
    sys.exit("Flow's listener did not start. Check model and macOS permissions.")
assert json.loads(run(flow, "doctor", "--json"))["cliCompatible"]
assert not (work / "forbidden").exists()

# Every turn exercises the signed helper, API ownership check, level stream,
# silence detection and real model. Nothing is submitted to a planner.
p = subprocess.Popen([flow, "desktop"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
events = queue.Queue()
def read():
    for line in p.stdout:
        events.put(json.loads(line))
    events.put({"event": "eof"})
threading.Thread(target=read, daemon=True).start()
def send(op):
    p.stdin.write(json.dumps({"op": op}) + "\n")
    p.stdin.flush()
try:
    send("listen")
    turns = []
    for _ in range(24):
        event = events.get(timeout=30)
        assert event["event"] not in ("error", "eof"), event
        if event["event"] == "progress" and event.get("text"):
            turns.append(event["text"].lower())
            if len(turns) >= 2 and "blue" in turns[-1]:
                break
    assert len(turns) >= 2 and "blue" in turns[-1], turns
    send("cancel")
    assert p.wait(timeout=10) == 0
finally:
    if p.poll() is None:
        p.kill()
        p.wait()
print("Two real voice drafts received. Listening stopped.")

run(engine, "settings", "set", "meetings.output_folder", work / "meetings")
run(engine, "labs", "on", "meeting-import-cli")
run(engine, "settings", "set", "meetings.enabled", "on")
reply = json.loads(run(engine, "meetings", "import", work / "voice.wav",
                       "--title", "Flow integration check", "--json"))
for _ in range(80):
    meetings = json.loads(run(engine, "meetings", "list", "--json"))["meetings"]
    if any(m["id"] == reply["id"] and m["status"] == "complete" for m in meetings):
        break
    time.sleep(.5)
else:
    sys.exit("Meeting import did not finish.")
assert "blue" in run(engine, "meetings", "show", reply["id"], "--md").lower()
assert any("blue" in f.read_text().lower() for f in (work / "meetings").glob("*.md"))
run(engine, "settings", "set", "meetings.enabled", "off")
run(engine, "labs", "off", "meeting-import-cli")
assert not (work / "forbidden").exists()
print("Labs toggle, meeting import, transcript and Markdown export passed.")
if (work / "panes").exists():
    run(engine, "window", "show")
    subprocess.run([work / "panes", str(pid)], check=True, timeout=60)
    pad = work / "engine/scratchpad.json"
    prompts = work / "engine/transform-prompts.json"
    assert json.loads(pad.read_text()) == {"active":0,"tabs":["First saved draft","Second saved draft"]}
    assert json.loads(prompts.read_text()) == {"Make brief":"Summarize this draft"}
    assert all(path.stat().st_mode & 0o077 == 0 for path in (pad, prompts))
    print("Scratchpad autosave and saved prompt verified in the disposable profile.")
if (work / "bar").exists():
    mode = {"name":"Practice test","applications":["Flow Practice"],"flow_style":"casual"}
    options = {"labs.liquid_glass_hud":True, "labs.dictation_style":True,
               "labs.dictation_style_choice":"polished", "dictation_processing.modes":[mode]}
    settings = work / "options.json"
    settings.write_text(json.dumps(options))
    run(engine,"settings","apply",settings,"--json")
    practice = bin_dir.parent / "Helpers/Flow Practice.app/Contents/MacOS/FlowPractice"
    subprocess.run([work / "bar",str(pid),engine,practice],check=True,timeout=30)
    saved = json.loads((work / "engine/settings.json").read_text())
    assert saved["labs"]["dictation_style_choice"] == "polished"
    assert saved["dictation_processing"]["modes"][0]["flow_style"] == "casual"
    for _ in range(25):
        entries = json.loads((work / "engine/history.json").read_text())["entries"]
        entry = next((e for e in entries if e.get("application") == "Flow Practice"),None)
        if entry and entry.get("recording_bytes"): break
        time.sleep(.1)
    assert entry and entry["final_text"].islower() and not entry["final_text"].endswith(".")
    audio = work / "engine/history-audio" / (str(entry["id"]) + ".wav")
    assert audio.stat().st_size == entry["recording_bytes"] > 44
    print("Casual applied to the pinned app, Global stayed Polished and History retained audio.")
PY
"$bin/FlowVoice" quit >/dev/null
wait "$pid"
pid=''
