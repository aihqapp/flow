#!/usr/bin/env python3
"""Run the named isolated ADR fixtures and detect missing gate coverage.

This is a check on test execution. It cannot certify a platform or replace
the adapter matrix and timing evidence in docs/computer-use-results.md.
"""
import contextlib
import io
import re
import runpy
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def check_browser_budget():
    """Validate the gate without running a benchmark or launching a helper."""
    report = runpy.run_path(str(ROOT / "scripts/plan-browser-benchmark.py"))["report"]
    normal = (1, 100., 101., "same")
    at_limit = (1, 105., 106., "same")
    off = [normal] * 100
    cases = [
        ("equal", off, True),
        ("below limit before rounding", [(1, 104.9999999, 106., "same")] * 100, True),
        ("median at limit", [at_limit] * 100, False),
        ("p95 at limit", off[:94] + [at_limit] * 6, False),
        ("one wrong result", off[:99] + [None], False),
        ("one different trace", off[:99] + [(1, 100., 101., "extra")], False),
    ]
    for label, on, expected in cases:
        with contextlib.redirect_stdout(io.StringIO()):
            actual = report({(2, False): off, (2, True): on}, 1, 100)
        if actual != expected:
            raise RuntimeError(f"Incorrect browser gate result for {label}")
    print(f"{len(cases)} browser benchmark gate checks passed.")


def main():
    check_browser_budget()
    run = subprocess.run(
        ["cargo", "test", "--locked", "--features", "computer-plans",
         "--bin", "flow", "--bin", "flow-control", "--test", "plan_protocol",
         "--test", "plan_focus", "--test", "interrupt_transport", "--test", "plan_recognition",
         "--no-fail-fast", "--", "--test-threads=2"],
        cwd=ROOT, stdout=subprocess.PIPE, text=True)
    if run.returncode:
        print(run.stdout)
        return run.returncode
    checks = {n: set() for n in range(1, 28)}
    passed = set(re.findall(r"^test (\S+) \.\.\. ok$", run.stdout, re.MULTILINE))
    for test in passed:
        name = test.rsplit("::", 1)[-1]
        for token in name.split("_"):
            if not re.fullmatch("a[0-9]{2}", token):
                break
            checks[int(token[1:])].add(test)
    missing = []
    for gate, tests in checks.items():
        print(f"A{gate}  {len(tests)} passing checks")
        if gate == 22:
            required = any(name.startswith("a22_") for name in tests)
        else:
            required = any("::plan::acceptance::" in name for name in tests)
        if not required:
            missing.append(gate)
    if missing:
        sys.exit(f"Missing isolated session or transport checks for {missing}")
    print(f"{len(set.union(*checks.values()))} distinct tagged Rust tests passed across 27 fixture groups.")
    return subprocess.call(["node", "--test", "src/computer/browser/planned/guard.test.js"], cwd=ROOT)


if __name__ == "__main__":
    sys.exit(main())
