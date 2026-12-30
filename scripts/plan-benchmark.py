#!/usr/bin/env python3
"""Run PATH_TO_FLOW {1,2} [RUNS] [tasks|buttons|delivery] on isolated controls."""
import json
import math
import os
from pathlib import Path
import socket
import statistics
import subprocess
import sys
import tempfile
import time

SOURCE = Path(__file__).read_text().split("\n", 1)[1]
LABELS = ("Blue", "Green", "Amber", "Orange", "Violet")


def controller():
    box = dict(x=0, y=0, width=640, height=480)
    win = dict(pid=42, window_id=17, launched=1, app_name="Fixture",
               title="Sample", bundle_id="fixture", bounds=box)
    counts = [0] * len(LABELS)
    fault = os.environ.get("FIXTURE_FAULT", "none")
    dispatched = 0
    home = Path(os.environ["HOME"])
    for line in sys.stdin:
        req = json.loads(line)
        cmd = req["cmd"]
        if cmd == "health":
            data = dict(ax_trusted=True, protocol=2, interrupt=True)
        elif cmd == "ax_windows":
            data = dict(roots=[win])
        elif cmd == "ax_snapshot":
            nodes = [dict(role="AXWindow", subrole="AXStandardWindow",
                          name="Sample", ref="c1", identity="a1", bounds=box)]
            for i, name in enumerate(LABELS):
                n = 2 + 3 * i
                nodes.append(dict(role="AXButton", subrole="AXIncrementArrow",
                                  name=name, ref=f"c{n}", identity=f"a{n}",
                                  parent=f"a{n+2}", enabled=True, actions=["AXPress"],
                                  operation="press_increment_arrow", counter=f"a{n+2}",
                                  bounds=dict(x=20, y=25+50*i, width=90, height=28)))
                nodes.append(dict(role="AXStaticText", name=name+" count",
                                  ref=f"c{n+1}", identity=f"a{n+1}", parent="a1",
                                  value=str(counts[i]),
                                  bounds=dict(x=160, y=25+50*i, width=60, height=28)))
                nodes.append(dict(role="AXIncrementor", name="", ref=f"c{n+2}",
                                  identity=f"a{n+2}", parent="a1", enabled=True,
                                  state=counts[i],
                                  bounds=dict(x=20, y=25+50*i, width=90, height=40)))
            if os.environ.get("FIXTURE_SURFACE") == "delivery":
                for button, owner in zip(nodes[1::3], nodes[3::3]):
                    button.update(operation="press_scroll_arrow")
                    del button["counter"]
                    owner["role"] = "AXScrollBar"
                    del owner["state"]
            if fault == "suppressed":
                # An unrelated observation changes. The requested counter does not.
                nodes.append(dict(role="AXStaticText", name="Clock", ref="c17", identity="a17",
                                  parent="a1", value=str(dispatched),
                                  bounds=dict(x=0, y=350, width=50, height=28)))
            data = dict(front_window=win, outline=nodes, truncated=False,
                        generation=1, continuous=True, document_id="1")
        elif cmd in ("act", "ax_press"):
            action = req["action"] if cmd == "act" else dict(kind="press", ref=req["ref"])
            assert action["kind"] == "press"
            ix = [f"c{2 + 3 * n}" for n in range(len(LABELS))].index(action["ref"])
            if os.environ.get("FIXTURE_SURFACE") == "delivery":
                assert action.get("operation") == "press_scroll_arrow"
                assert "from" not in action
            elif "observation" in req:
                assert action["operation"] == "press_increment_arrow"
                assert action["from"] == counts[ix]
            dispatched += 1
            if fault != "suppressed" or ix != 0:
                counts[ix] += 1
            with (home / "trace").open("a") as log:
                print(ix, counts[ix], file=log)
            if fault == "lost-ack":
                return  # Acted, then disconnected before replying.
            data = dict(dispatched=True)
        else:
            raise ValueError(cmd)
        print(json.dumps(dict(id=req["id"], ok=True, code="ok", **data)), flush=True)


def exercise(binary, protocol, size, *, fault="none", planner=None, vision=False, surface="tasks"):
    """Measure the real desktop helper and a fixture-owned independent effect log."""
    from contextlib import nullcontext
    from threading import Timer

    assert fault in ("none", "suppressed", "lost-ack") and 1 <= size <= len(LABELS)

    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        path = home / "controller"
        path.write_text(f"#!{sys.executable}\n" + SOURCE)
        path.chmod(0o700)
        env = dict(HOME=tmp, FLOW_ENGINE_DIR=tmp, PATH=tmp, ISOLATED_COUNTER="1",
                   FIXTURE_FAULT=fault, FIXTURE_SURFACE=surface, TMPDIR=tmp, CODEX_HOME=str(home / "fake-account"))
        cmd = [binary, "desktop"]
        options = dict(cwd=tmp, env=env, text=True)
        check = subprocess.run(cmd, input=json.dumps(dict(op="controller", controller=str(path)))+"\n",
                               capture_output=True, timeout=8, check=True, **options)
        identity = json.loads(check.stdout)["identity"]
        goal = ", then ".join("Click " + name for name in LABELS[:size])
        if planner:
            goal = "Please activate these buttons in order: " + ", ".join(LABELS[:size])
        req = dict(op="start", pid=42, provider="offline", text=goal, vision=False,
                   allow_switch=False, controller=str(path), identity=identity)
        if protocol == 2:
            req.update(protocol=2, review_mode="plan", local_vision=vision)
        if surface != "tasks":
            assert not planner and not vision
            req = dict(op="computer", text="Press Blue twice" if surface == "delivery" else goal,
                       controller=str(path), identity=identity, pid=42)
            if protocol == 2:
                req.update(protocol=2, review_mode="plan")
        provider = planner(home, protocol, size) if planner else nullcontext("offline")
        reader, writer = socket.socketpair()
        with reader, writer, provider as name, subprocess.Popen(
                cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=writer, **options) as process:
            if surface == "tasks":
                req["provider"] = name
            timer = Timer(15, process.kill)
            timer.start()
            start = time.monotonic_ns()
            first, approvals, shares = None, 0, 0
            evt = {}
            try:
                print(json.dumps(req), file=process.stdin, flush=True)
                for line in process.stdout:
                    evt = json.loads(line)
                    if evt["event"] in ("approval", "review", "preview"):
                        reply = dict(op="approve", token=evt["token"])
                        if protocol == 2:
                            reply.update(op="decide", decision="approve", session=evt["session"],
                                         prompt=evt["prompt"], revision=evt["revision"])
                        if evt.get("kind") == "share":
                            shares += 1
                        else:
                            approvals += 1
                            first = first or time.monotonic_ns()
                        print(json.dumps(reply), file=process.stdin, flush=True)
                    elif evt["event"] != "progress" or evt.get("paused"):
                        break
                end = time.monotonic_ns()
                process.stdin.close()
                process.wait(timeout=6)
            finally:
                timer.cancel()
                timer.join()
                if process.poll() is None:
                    process.kill()
                    process.wait()
        trace = (home / "trace").read_text().splitlines() if (home / "trace").exists() else []
        actions, effects = [], []
        for line in trace:
            ix, count = map(int, line.split())
            actions.append(ix)
            effects.append(count)
        calls = (home / "calls").read_text().splitlines() if (home / "calls").exists() else []
        expected = actions == list(range(size)) and effects == [1] * size
        reported = evt.get("event") == "result" and (
            evt.get("outcome") == "verified" if protocol == 2 else
            not planner or "Each requested counter increased once" in evt["text"])
        if surface == "delivery":
            expected = actions == [0, 0] and effects == [1, 2]
            reported = (evt.get("event") == "result" and evt.get("outcome") == "sent"
                        and evt.get("receipts") == [dict(ordinal=i, outcome="sent") for i in (1, 2)])
        return dict(correct=reported and expected, reported=reported, actions=actions, effects=effects,
                    event=evt.get("event", "timeout"), outcome=evt.get("outcome"),
                    calls=len(calls), shares=shares, reviews=approvals,
                    approval_ms=(end-(first or start))/1e6, submit_ms=(end-start)/1e6)


def trial(binary, protocol, size, surface):
    result = exercise(binary, protocol, size, surface=surface)
    if not result["correct"]:
        print("Stopped", result["event"], result["actions"], file=sys.stderr)
    return tuple(result[k] for k in ("correct", "reviews", "approval_ms", "submit_ms"))


def percentiles(data):
    """Unrounded median and nearest-rank p95. Round only for presentation."""
    ordered = sorted(data)
    return statistics.median(ordered), ordered[math.ceil(.95 * len(ordered)) - 1]


def run():
    binary, protocol = str(Path(sys.argv[1]).resolve()), int(sys.argv[2])
    assert protocol in (1, 2)
    runs = int(sys.argv[3]) if len(sys.argv)>3 else 100
    surface = sys.argv[4] if len(sys.argv) > 4 else "tasks"
    if surface not in ("tasks", "buttons", "delivery") or (surface == "delivery" and protocol != 2) or runs <= 0:
        raise SystemExit("Use tasks or buttons, or delivery with protocol 2, and a positive trial count")
    failed = False
    for size in ((2,) if surface == "delivery" else (1, 5)):
        results = [trial(binary, protocol, size, surface) for _ in range(runs)]
        passed = [r for r in results if r[0]]
        failed |= len(passed) != runs
        stats = dict(protocol=protocol, surface=surface, steps=size, runs=runs, correct=len(passed))
        for pos, label in enumerate(("reviews", "approval_ms", "submit_ms"), 1):
            if passed:
                stats[label] = [round(t, 2) for t in percentiles(r[pos] for r in passed)]
        print(json.dumps(stats), flush=True)
    raise SystemExit(int(failed))


if __name__ == "__main__":
    if os.environ.get("ISOLATED_COUNTER") == "1":
        controller()
    else:
        run()
