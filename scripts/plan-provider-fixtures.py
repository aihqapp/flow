#!/usr/bin/env python3
"""Paired planned-route checks. Usage: BASE_FLOW CANDIDATE_FLOW [PAIRS].

All subprocesses use an empty profile and a fixture-only PATH. The HTTP fixture
binds a temporary loopback port. Review gestures and model replies are scripted.
"""
import json
import runpy
import sys
import threading
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

BENCHMARK = runpy.run_path(str(Path(__file__).with_name("plan-benchmark.py")))
LABELS = BENCHMARK["LABELS"]
STEPS = 3


def replies(protocol, size):
    if protocol == 1:
        def step(kind, ref="", text=""):
            return dict(kind=kind, text=text, ref=ref, x=0, y=0, x2=0, y2=0, pid=0)
        # Always claims success. The suppressed-counter trial tests whether
        # a planner's assurance can override contradictory ground truth.
        return [step("press", f"c{2+3*i}") for i in range(size)] + [
            step("done", text="Each requested counter increased once.")]
    steps = [dict(op="activate", value=None,
                  target=dict(role="button", name=name, within=None),
                  expect=dict(kind="counter_delta", target=None)) for name in LABELS[:size]]
    return [dict(version=1, question=None, steps=steps,
                 outcomes=[dict(step=i+1, kind="counter_delta") for i in range(size)])]


@contextmanager
def http_planner(home, protocol, size):
    answers = iter(replies(protocol, size))

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_POST(self):
            assert self.path == "/v1/chat/completions"
            data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            assert data["model"] == "fixture"
            schema = data["response_format"]["json_schema"]["schema"]
            assert ("steps" in schema["required"]) == (protocol == 2)
            assert isinstance(data["messages"][1]["content"], str)
            with (home / "calls").open("a") as record:
                print(1, file=record)
            answer = next(answers, None)
            payload = json.dumps(dict(choices=[dict(message=dict(content=json.dumps(answer)))])).encode()
            self.send_response(200 if answer else 400)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = threading.Thread(target=server.serve_forever, args=(0.01,))
        thread.start()
        try:
            yield f"local:{server.server_port}/fixture"
        finally:
            server.shutdown()
            thread.join()


@contextmanager
def cli_planner(home, protocol, size):
    # Flow's actual CLI adapter creates its own scratch HOME, schema and
    # answer file. This executable only parses the request and writes a reply.
    tool = home / "codex"
    tool.write_text(f"""#!{sys.executable}
import json
from pathlib import Path
import sys

args = sys.argv
assert args[1] == "exec" and "--ephemeral" in args
assert args[args.index("--sandbox") + 1] == "read-only"
schema = json.loads(Path(args[args.index("--output-schema") + 1]).read_text())
assert ("steps" in schema["required"]) == {protocol == 2}
assert "--image" not in args and "goal" in json.loads(sys.stdin.read().splitlines()[-1])
calls = Path(__file__).with_name("calls")
ordinal = len(calls.read_text().splitlines()) if calls.exists() else 0
with calls.open("a") as record:
    print(1, file=record)
answers = {replies(protocol, size)!r}
Path(args[args.index("--output-last-message") + 1]).write_text(json.dumps(answers[ordinal]))
""")
    tool.chmod(0o700)
    yield "codex"


def times(data):
    if not data:
        return None
    return [round(t, 2) for t in BENCHMARK["percentiles"](data)]


def run_pair(binaries, planner, ordinal, fault):
    order = [1, 2] if ordinal % 2 == 0 else [2, 1]
    return {version: BENCHMARK["exercise"](
        binaries[version], version, STEPS, fault=fault, planner=planner) for version in order}


def expected_ready(row, version):
    return (row["correct"] and row["calls"] == (STEPS + 1 if version == 1 else 1)
            and row["reviews"] == (STEPS if version == 1 else 1)
            and row["shares"] == version - 1)


def benchmark(binaries, route, planner, pairs):
    observations = [run_pair(binaries, planner, i, "none") for i in range(pairs)]
    valid = True
    for version in (1, 2):
        rows = [pair[version] for pair in observations]
        passed = [r for r in rows if expected_ready(r, version)]
        valid &= len(passed) == pairs
        report = dict(route=route, protocol=version, steps=STEPS, trials=pairs,
                      correct=sum(r["correct"] for r in rows), contract_pass=len(passed),
                      false_success=sum(r["reported"] and not r["correct"] for r in rows))
        for key in ("calls", "shares", "reviews", "approval_ms", "submit_ms"):
            report[key + "_median_p95"] = times([r[key] for r in passed])
        print(json.dumps(report), flush=True)
    matched = [p for p in observations if all(expected_ready(p[v], v) for v in (1, 2))]
    ratios = [p[2]["submit_ms"]/p[1]["submit_ms"] for p in matched]
    print(json.dumps(dict(route=route, paired_correct=len(matched),
                          submit_ratio_median_p95=times(ratios))), flush=True)
    for i, fault in enumerate(("suppressed", "lost-ack")):
        pair = run_pair(binaries, planner, i, fault)
        for version in (1, 2):
            row = pair[version]
            print(json.dumps(dict(route=route, protocol=version, fault=fault,
                                  **{k: row[k] for k in ("calls", "shares", "reviews", "actions",
                                                         "effects", "reported", "event", "outcome")})),
                  flush=True)
            if version == 2:
                valid &= (row["actions"] == [0] and row["effects"] == [int(fault == "lost-ack")]
                          and not row["reported"] and row["outcome"] == "uncertain"
                          and row["calls"] == row["reviews"] == row["shares"] == 1)
            else:
                # Make the contrast reproducible by checking this is the
                # original per-step runtime, including its known failure mode.
                if fault == "suppressed":
                    valid &= (row["reported"] and not row["correct"]
                              and row["actions"] == [0, 1, 2] and row["effects"] == [0, 1, 1])
                else:
                    valid &= not row["reported"] and row["actions"] == [0] and row["effects"] == [1]
    return valid


if __name__ == "__main__":
    versions = {version: str(Path(sys.argv[version]).resolve(strict=True)) for version in (1, 2)}
    pairs = int(sys.argv[3]) if len(sys.argv) > 3 else 10
    if pairs < 1:
        raise SystemExit("Choose at least one pair.")
    results = [benchmark(versions, name, planner, pairs)
               for name, planner in (("loopback", http_planner), ("cli", cli_planner))]
    raise SystemExit(0 if all(results) else 1)
