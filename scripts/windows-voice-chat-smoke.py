"""Exercise local Ask's automatic end of speech. Requires a disposable Flow
host already launched with HEX_AUDIO_FIXTURE and a local model. No CLI provider.
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor


def main(folder: Path, expected: str):
    for key in ("FLOW_DATA_DIR", "FLOW_ENGINE_DIR", "HEX_AUDIO_FIXTURE"):
        if not Path(os.environ[key]).is_absolute():
            raise ValueError(f"Expected an absolute fixture path for {key}")
    if not Path(os.environ["HEX_AUDIO_FIXTURE"]).is_file() or not expected.strip():
        raise ValueError("Provide a synthetic WAV and its expected phrase")
    # Require the fixture host to be listening and reporting the audio fixture.
    status = subprocess.run(
        [folder / "FlowVoice.exe", "status", "--json"], check=True,
        capture_output=True, timeout=10,
    )
    info = json.loads(status.stdout)
    if info["capture"]["state"] != "idle" or info["meeting"]["state"] != "idle":
        raise RuntimeError("Fixture host is busy")
    log = Path(os.environ["FLOW_ENGINE_DIR"]) / "logs/live.ndjson"
    recent = log.read_text(encoding="utf-8").splitlines()
    state = next(json.loads(line) for line in reversed(recent) if json.loads(line)["kind"] == "state")
    if state.get("device") != "Audio fixture" or state["state"] != "listening":
        raise RuntimeError("The host did not report synthetic input")
    # The watcher must never return a transcription or leave the mic occupied.
    for cancel in ("early", "armed", "none"):
        start = time.monotonic()
        with subprocess.Popen(
            [folder / "flow.exe", "desktop"], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, encoding="utf-8",
        ) as proc:
            proc.stdin.write('{"op":"watchspeech"}\n')
            if cancel == "early":
                proc.stdin.write('{"op":"cancel"}\n')
            proc.stdin.flush()
            prefix = []
            try:
                if cancel == "armed":
                    with ThreadPoolExecutor(max_workers=1) as reader:
                        try:
                            prefix.append(json.loads(reader.submit(proc.stdout.readline).result(10)))
                            if prefix != [{"event": "ready"}]:
                                raise RuntimeError("Watcher did not arm")
                            proc.stdin.write('{"op":"cancel"}\n')
                            proc.stdin.flush()
                        except BaseException:
                            proc.kill()
                            raise
                proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
            events = prefix + [json.loads(line) for line in proc.stdout]
            sequence = {
                "early": ["cancelled"],
                "armed": ["ready", "cancelled"],
                "none": ["ready", "speech", "closed"],
            }[cancel]
            if proc.returncode or events != [{"event": name} for name in sequence]:
                raise RuntimeError("Unexpected speech interruption events")
            status = subprocess.run(
                [folder / "FlowVoice.exe", "status", "--json"], check=True,
                capture_output=True, timeout=10,
            )
            if json.loads(status.stdout)["capture"]["state"] != "idle":
                raise RuntimeError("Speech watcher retained the microphone")
            print(f"PASS microphone released, cancel={cancel}, {time.monotonic()-start:.2f}s")
    for follow_up in (False, True):
        start = time.monotonic()
        with subprocess.Popen(
            [folder / "flow.exe", "desktop"], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, encoding="utf-8",
        ) as proc:
            proc.stdin.write(json.dumps({
                "op": "record", "autoFinish": True, "afterPlayback": follow_up,
            }) + "\n")
            proc.stdin.flush()
            try:
                proc.wait(timeout=45)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
            events = [json.loads(line) for line in proc.stdout]
            if proc.returncode or not events or events[-1]["event"] != "transcript":
                raise RuntimeError("Automatic transcription did not complete")
            if expected.casefold() not in events[-1]["text"].casefold():
                raise RuntimeError("Expected phrase missing from transcription")
            print(f"PASS automatic capture, afterPlayback={follow_up}, {time.monotonic()-start:.2f}s")


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(), sys.argv[2])
