#!/usr/bin/env python3
"""Matched release builds with fixed input counts in disposable copies only.

    python3 scripts/plan-compare.py --runs 100 --pairs 10
    python3 scripts/plan-compare.py --paired-only --runs 500
Display medians and nearest-rank p95 for successful attempts. Report every
failure separately. The synthetic planner tests include negative controls.
"""
import argparse
import json
import runpy
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
build = runpy.run_path(str(SCRIPTS / "plan-browser-benchmark.py"))["benchmark_build"]
bench = runpy.run_path(str(SCRIPTS / "plan-benchmark.py"))
exercise = bench["exercise"]


def report(rows, size, protocol, vision):
    correct = [r for r in rows if r["correct"]]
    stats = dict(steps=size, protocol=protocol, local_vision=vision, runs=len(rows), correct=len(correct))
    for key in ("approval_ms", "submit_ms", "reviews"):
        if correct:
            stats[key] = [round(t, 3) for t in bench["percentiles"](r[key] for r in correct)]
    print(json.dumps(stats), flush=True)
    return len(rows) == len(correct)


def paired(work, runs):
    """Compare adjacent plan runs without the older runner between them."""
    binary = build(work, work / "unused", None)
    passed = True
    for size in (1, 5):
        groups = {False: [], True: []}
        for n in range(runs):
            for vision in ((False, True) if n % 2 == 0 else (True, False)):
                groups[vision].append(exercise(binary, 2, size, vision=vision))
        times = {}
        for vision, rows in groups.items():
            passed &= report(rows, size, 2, vision)
            times[vision] = bench["percentiles"](r["approval_ms"] for r in rows)
        ratios = [b / a for a, b in zip(times[False], times[True])]
        correct = all(r["correct"] and r["outcome"] == "verified" and r["reviews"] == 1
                      and r["calls"] == r["shares"] == 0 for rows in groups.values() for r in rows)
        limits = (250, 500) if size == 1 else (1000, 2000)
        ready = all(t <= limit for pair in times.values() for t, limit in zip(pair, limits))
        within = all(r <= 1.05 for r in ratios)
        print(json.dumps(dict(steps=size, exact_effects=correct, ready=ready,
                              overhead_percent=[round(100*(r-1), 4) for r in ratios],
                              within_five_percent=within)), flush=True)
        passed &= correct and ready and within
    return int(not passed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", default="d120cfd")
    parser.add_argument("--runs", type=int, default=100)
    parser.add_argument("--pairs", type=int, default=10)
    parser.add_argument("--paired-only", action="store_true", help="Only compare vision off/on in plan mode.")
    args = parser.parse_args()
    if args.paired_only:
        if args.runs < 100:
            parser.error("Use at least 100 matched trials for each group.")
        with tempfile.TemporaryDirectory(prefix="flow-counter-pairs-") as tmp:
            return paired(Path(tmp), args.runs)
    if min(args.runs, args.pairs) < 1:
        parser.error("Use positive trial counts")
    baseline = subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", args.base + "^{commit}"],
        cwd=SCRIPTS.parent, text=True).strip()
    failed = False
    with tempfile.TemporaryDirectory(prefix="flow-counter-bench-") as tmp:
        work = Path(tmp)
        # No browser work is requested. The disposable copies also have
        # their browser path pinned to a nonexistent executable.
        before, after = [build(work, work / "unused", ref) for ref in (baseline, None)]
        for size in (1, 5):
            results = {(1, False): [], (2, False): [], (2, True): []}
            for n in range(args.runs):
                groups = list(results)
                order = groups[n % 3:] + groups[:n % 3]
                for protocol, vision in order:
                    binary = before if protocol == 1 else after
                    results[protocol, vision].append(exercise(binary, protocol, size, vision=vision))
            for (protocol, vision), rows in results.items():
                failed |= not report(rows, size, protocol, vision)
        subprocess.run([sys.executable, SCRIPTS / "plan-provider-fixtures.py",
                        before, after, str(args.pairs)], check=True)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
