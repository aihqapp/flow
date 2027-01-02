"""Exercise a running disposable Windows Flow instance using synthetic input."""

import ctypes
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from threading import Timer


def hud_workers(pid):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenThread.restype = w.HANDLE
    ids = subprocess.check_output(
        ["powershell.exe", "-NoProfile", "-Command", f"(Get-Process -Id {pid}).Threads.Id"],
        text=True,
    )
    workers = 0
    for tid in map(int, ids.split()):
        handle = kernel.OpenThread(0x800, False, tid)
        if not handle:
            continue  # A short-lived thread may have already exited.
        try:
            description = w.LPWSTR()
            if kernel.GetThreadDescription(w.HANDLE(handle), ctypes.byref(description)) >= 0:
                workers += description.value == "hud-release"
                kernel.LocalFree(description)
        finally:
            kernel.CloseHandle(w.HANDLE(handle))
    return workers


def cancel(helper):
    with subprocess.Popen([helper, "desktop"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as child:
        watchdog = Timer(30, child.kill)
        watchdog.start()
        try:
            child.stdin.write('{"op":"record"}\n')
            child.stdin.flush()
            if json.loads(child.stdout.readline()) != {"event": "recording"}:
                raise RuntimeError("Fixture recording failed")
            time.sleep(0.15)
            out, _ = child.communicate('{"op":"cancel"}\n', timeout=15)
            if child.returncode or json.loads(out) != {"event": "cancelled"}:
                raise RuntimeError("Fixture cancellation failed")
        finally:
            watchdog.cancel()
            if child.poll() is None:
                child.kill()


if __name__ == "__main__":
    helper = Path(sys.argv[1]).resolve(strict=True)
    pid = int(sys.argv[2])
    if os.name != "nt" or not all(os.environ.get(k) for k in
                                    ("FLOW_ENGINE_DIR", "FLOW_DATA_DIR", "HEX_AUDIO_FIXTURE")):
        raise RuntimeError("Use only with an isolated Windows audio fixture")
    discovery = Path(os.environ["FLOW_ENGINE_DIR"]) / "local-api.json"
    if json.loads(discovery.read_bytes())["pid"] != pid:
        raise RuntimeError("Unexpected fixture process")
    for _ in range(30):
        cancel(helper)
    time.sleep(2)
    count = hud_workers(pid)
    if count != 1:
        raise RuntimeError(f"Expected one sleeping HUD worker, found {count}")
    print("30 cancellations, one pending HUD cleanup")
