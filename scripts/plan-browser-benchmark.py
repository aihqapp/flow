#!/usr/bin/env python3
"""Compare the existing and planned browser runners on immediate CDP replies.

    python3 scripts/plan-browser-benchmark.py --runs 100

    python3 scripts/plan-browser-benchmark.py --paired-only --runs 1000

Release builds use disposable sources with a fixed Chromium peer, fixed
physical input counts and no post-timing crash reporter grace period. The
peer uses a socket, never a port or a real browser. The helper runs offline.
This measures orchestration and verifies the complete destination trace.
It cannot measure rendering, website behavior, OCR, user or model latency.
"""
import json
import os
from pathlib import Path
import sys


def peer():
    """Reply over Chromium's private pipe descriptors in the child process."""
    root = Path.home().parent
    if Path(__file__).name != "browser-peer" or not (root / "isolated").is_file():
        raise RuntimeError("This peer requires the private benchmark harness.")
    url = "about:blank"
    count = 0
    methods = []

    def send(frame):
        data = json.dumps(frame, separators=(",", ":")).encode() + b"\0"
        while data:
            data = data[os.write(4, data):]

    def respond(message):
        nonlocal url, count
        method = message["method"]
        params = message.get("params")
        result = {}
        destination = None
        if method == "Browser.close":
            (root / "methods").write_text(json.dumps(methods))
            sys.exit(0)
        methods.append(method)
        if method == "Target.getTargets":
            result = dict(targetInfos=[dict(type="page", targetId="T", title="Guide", url=url)])
        elif method == "Page.getNavigationHistory":
            result = dict(currentIndex=0, entries=[dict(id=count, url=url)])
        elif method == "Target.attachToTarget":
            result = dict(sessionId="S")
        elif method == "Page.getFrameTree":
            result = dict(frameTree=dict(frame=dict(id="F", url=url, loaderId=str(count))))
        elif method == "Page.createIsolatedWorld":
            result = dict(executionContextId=count + 1)
        elif method == "Page.navigate":
            destination = params["url"]
            result = dict(frameId="F")
        elif method == "Runtime.evaluate":
            # Inspect the bundled DOM function's literal argument only.
            # Never execute the supplied JavaScript.
            expression = params["expression"]
            cmd = None if expression.endswith("(null)") else json.JSONDecoder().raw_decode(
                expression.split("})\n(", 1)[1])[0]
            if cmd is None or cmd["op"] == "observe":
                row = dict(role="heading", ref="2", parent="1", name="Guide",
                           within="", enabled=True, hit=True, value="Guide")
                snap = dict(url=url, root="1", title="Guide", visible=True,
                            text="Public guide page " + str(count), selection="", tables="",
                            scroll=0, outline=[row])
                result = dict(result=dict(value=snap))
            elif cmd["op"] == "navigate" and cmd["url"] == url:
                destination = cmd["destination"]
                result = dict(result=dict(value=True))
            else:
                raise RuntimeError("Unexpected page operation.")
        elif method not in ("Browser.setDownloadBehavior", "Target.setDiscoverTargets",
                            "Page.enable", "Runtime.enable", "Network.enable"):
            raise RuntimeError("Unexpected browser command.")
        if destination is not None:
            with (root / "trace").open("a") as log:
                print(destination, file=log)
            count += 1
            url = destination
            send(dict(sessionId="S", method="Page.frameNavigated",
                      params=dict(frame=dict(id="F", url=url))))
        reply = dict(id=message["id"], result=result)
        if "sessionId" in message:
            reply["sessionId"] = message["sessionId"]
        send(reply)

    pending = b""
    while chunk := os.read(3, 65536):
        pending += chunk
        while b"\0" in pending:
            frame, pending = pending.split(b"\0", 1)
            respond(json.loads(frame))


if __name__ == "__main__" and "--remote-debugging-pipe" in sys.argv:
    peer()
    sys.exit(0)

import argparse
import io
import runpy
import select
import shutil
import socket
import subprocess
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ("Cargo.toml", "Cargo.lock", "src")


def source_copy(work, base):
    """Never patch the user's tree. Include current untracked source files."""
    directory = work / ("original" if base else "candidate")
    directory.mkdir()
    if base:
        archive = subprocess.check_output(
            ["git", "archive", "--format=zip", base, "--", *SOURCES], cwd=ROOT)
        with zipfile.ZipFile(io.BytesIO(archive)) as contents:
            contents.extractall(directory)
    else:
        files = subprocess.check_output(
            ["git", "ls-files", "-z", "-co", "--exclude-standard", "--", *SOURCES], cwd=ROOT)
        for name in files.decode().strip("\0").split("\0"):
            original = ROOT / name
            if original.is_file() and not original.is_symlink():
                (directory / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(original, directory / name)
    return directory


def benchmark_build(work, peer_path, base):
    folder = source_copy(work, base)
    pipe = folder / "src/computer/browser/pipe.rs"
    code = pipe.read_text()
    start = code.index("        let executable = [")
    end = code.index("        let profile", start)
    code = code[:start] + '        let executable = Path::new(env!("FLOW_BROWSER_BENCH_PEER"));\n' + code[end:]
    if code.count("Command::new(executable)") != 1 or "--remote-debugging-pipe" not in code:
        raise RuntimeError("Unexpected browser launch code. Cannot isolate browser.")
    # Skip only the post-exit Chrome crash reporter wait outside both clocks.
    grace = "std::thread::sleep(Duration::from_millis(200));"
    if code.count(grace) != 1 or code.index(grace) < code.index("Browser.close"):
        raise RuntimeError("Unexpected browser teardown. Cannot isolate peer.")
    pipe.write_text(code.replace(grace, ""))
    stamp = folder / "src/takeover.rs"
    code = stamp.read_text()
    start = code.index("    pub(crate) fn now()")
    end = code.index("    pub(crate) fn check", start)
    stamp.write_text(code[:start] + "    pub(crate) fn now() -> Self { Self([0; 9]) }\n" + code[end:])
    command = ["cargo", "build", "--offline", "--locked", "--release", "--bin", "flow"]
    if not base:
        command.extend(["--features", "computer-plans"])
    target = work / "target"
    subprocess.run(command, cwd=folder, check=True,
                   env=dict(os.environ, CARGO_TARGET_DIR=str(target), FLOW_BROWSER_BENCH_PEER=str(peer_path)))
    binary = folder / "helper"
    shutil.copy2(target / "release/flow", binary)
    return binary


def events(process):
    deadline = time.monotonic() + 15
    pending = b""
    while True:
        if not select.select([process.stdout], [], [], max(0, deadline - time.monotonic()))[0]:
            raise TimeoutError("Timed out waiting for fixture reply.")
        chunk = os.read(process.stdout.fileno(), 65536)
        if not chunk:
            return
        pending += chunk
        while b"\n" in pending:
            raw, pending = pending.split(b"\n", 1)
            yield json.loads(raw)


def trial(binary, protocol, size, vision=False, *, resume=False):
    urls = [f"https://example.org/chapter/{i}" for i in range(size)]
    goal = ", then ".join("Open " + u for u in urls)
    request = dict(op="browser", provider="offline", text=goal)
    if protocol == 2:
        request.update(protocol=2, review_mode="action" if resume else "plan", local_vision=vision)
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        (home / "isolated").touch()
        env = dict(HOME=tmp, TMPDIR=tmp, PATH="/usr/bin:/bin", FLOW_ENGINE_DIR=tmp)
        reader, writer = socket.socketpair()
        with reader, writer, subprocess.Popen(
            [binary, "desktop"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=writer,
            cwd=tmp, env=env, text=True,
        ) as process:
            reviews, first, finished = 0, None, None
            passed = False
            pending = None
            resumed = 0
            reader.settimeout(2)
            start = time.monotonic_ns()
            print(json.dumps(request), file=process.stdin, flush=True)
            try:
                for event in events(process):
                    kind = event["event"]
                    if kind in ("approval", "review"):
                        if resume and event["current"] == 2 and resumed < 2:
                            if pending and (pending["token"] == event["token"]
                                            or pending["revision"] >= event["revision"]):
                                raise RuntimeError("Reused authorization on resume.")
                            pending = event
                            reader.sendall(b"!")
                            pause = dict(op="pause", session=event["session"], revision=event["revision"])
                            print(json.dumps(pause), file=process.stdin, flush=True)
                            continue
                        if resume and pending and (event["current"] != 2
                                                   or event["revision"] <= pending["revision"]
                                                   or event["token"] == pending["token"]
                                                   or event["session"] != pending["session"]):
                            raise RuntimeError("Fresh review did not bind the remaining step.")
                        reply = dict(op="approve", token=event["token"])
                        if protocol == 2:
                            reply.update(op="decide", decision="approve", session=event["session"],
                                         prompt=event["prompt"], revision=event["revision"])
                        reviews += 1
                        first = first or time.monotonic_ns()
                        print(json.dumps(reply), file=process.stdin, flush=True)
                    elif resume and kind == "progress" and event.get("paused"):
                        if reader.recv(1) != b"R" or len(event["receipts"]) != 1:
                            raise RuntimeError("Pause failed to confirm the first verified action.")
                        resumed += 1
                        reply = dict(op="resume", session=event["session"], revision=event["revision"])
                        print(json.dumps(reply), file=process.stdin, flush=True)
                    elif kind == "progress" and not event.get("paused"):
                        if protocol == 2 and event.get("text") == f"Step {size} · verified":
                            finished = time.monotonic_ns()
                    elif protocol == 1 and kind == "question" and event["text"].startswith("Browser session"):
                        # End both timers at the checked task completion,
                        # before the temporary browser is torn down.
                        finished = time.monotonic_ns()
                        reply = dict(op="answer", token=event["token"], text="finish")
                        print(json.dumps(reply), file=process.stdin, flush=True)
                    else:
                        passed = kind == "result" and (protocol == 1 or event.get("outcome") == "verified")
                        break
                process.stdin.close()
                process.wait(timeout=5)
            finally:
                if process.poll() is None:
                    process.kill()
        trace = (home / "trace").read_text().splitlines() if (home / "trace").exists() else []
        if not (passed and first and finished and trace == urls and process.returncode == 0
                and reviews == (size if protocol == 1 or resume else 1)
                and (not resume or resumed == 2) and (home / "methods").is_file()):
            return None
        if protocol == 2 and event["receipts"] != [
                dict(ordinal=i + 1, outcome="verified") for i in range(size)]:
            return None
        return reviews, (finished - first) / 1e6, (finished - start) / 1e6, (home / "methods").read_text()


percentiles = runpy.run_path(str(ROOT / "scripts/plan-benchmark.py"))["percentiles"]


def report(groups, size, runs):
    passed = True
    times = {}
    for (protocol, vision), results in groups.items():
        correct = [r for r in results if r is not None]
        passed &= len(correct) == runs
        stats = dict(protocol=protocol, steps=size, local_vision=vision, runs=runs, correct=len(correct))
        if correct:
            for i, key in enumerate(("reviews", "approval_ms", "submit_ms")):
                values = percentiles(r[i] for r in correct)
                if protocol == 2 and key == "approval_ms":
                    times[vision] = values
                stats[key] = [round(n, 6) for n in values]
        print(json.dumps(stats), flush=True)
    if not passed:
        return False
    identical = all(a[3] == b[3] for a, b in zip(groups[2, False], groups[2, True]))
    ratios = [b/a for a, b in zip(times[False], times[True])]
    limits = (250, 500) if size == 1 else (1000, 2000)
    ready = all(t <= limit for pair in times.values() for t, limit in zip(pair, limits))
    within = all(r < 1.05 for r in ratios)
    print(json.dumps(dict(steps=size, identical_commands=identical, ready=ready,
                          overhead_percent=[round(100*(r-1), 4) for r in ratios],
                          under_five_percent=within)), flush=True)
    return identical and ready and within


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", default="d120cfd")
    parser.add_argument("--runs", type=int, default=100)
    parser.add_argument("--paired-only", action="store_true",
                        help="Gate matched v2 trials on accuracy, command parity and <5%% overhead.")
    args = parser.parse_args()
    if args.paired_only and args.runs < 100:
        parser.error("The paired gate requires at least 100 trials per variant.")
    if args.runs <= 0:
        parser.error("Use a positive trial count.")
    failed = False
    with tempfile.TemporaryDirectory(prefix="flow-browser-bench-") as tmp:
        work = Path(tmp)
        peer_path = work / "browser-peer"
        peer_path.write_text(f"#!{sys.executable}\n" + Path(__file__).read_text().split("\n", 1)[1])
        peer_path.chmod(0o700)
        binaries = {2: benchmark_build(work, peer_path, None)}
        if not args.paired_only:
            baseline = subprocess.check_output(
                ["git", "rev-parse", "--verify", "--end-of-options", args.base + "^{commit}"],
                cwd=ROOT, text=True).strip()
            binaries[1] = benchmark_build(work, peer_path, baseline)
        if not trial(binaries[2], 2, 2, resume=True):
            raise RuntimeError("Private browser could not pause twice and resume without replay.")
        for size in (1, 5):
            groups = {(1, False): [], (2, False): [], (2, True): []}
            if args.paired_only:
                del groups[1, False]
            for i in range(args.runs):
                order = list(groups)
                if i % 2:
                    order.reverse()
                for protocol, vision in order:
                    groups[protocol, vision].append(trial(binaries[protocol], protocol, size, vision))
            failed |= not report(groups, size, args.runs)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
