"""Exercise isolated helpers without a provider or a desktop."""

import json, os, shutil, subprocess, sys, tempfile
from pathlib import Path

with tempfile.TemporaryDirectory(prefix="Flow Δ ") as tmp:
    root = Path(tmp)

    def run(name, *args, data=""):
        exe = root / (name + (".exe" if os.name == "nt" else ""))
        shutil.copy2(Path(sys.argv[1]) / exe.name, exe)
        env = {
            key: os.environ[key]
            for key in ("SystemRoot", "WINDIR")
            if key in os.environ
        }
        env.update(
            HOME=tmp,
            USERPROFILE=tmp,
            TEMP=tmp,
            TMP=tmp,
            FLOW_DATA_DIR=str(root / "data"),
            FLOW_ENGINE_DIR=str(root / "engine"),
        )
        return subprocess.run(
            [exe, *args],
            cwd=root,
            env=env,
            input=data,
            capture_output=True,
            text=True,
            check=True,
            timeout=15,
        ).stdout

    result = run(
        "flow-control", data='{"id":5,"cmd":"invalid","text":"synthetic-secret"}\n'
    )
    reply = json.loads(result)
    if reply["id"] != 5 or reply["ok"] is not False or "synthetic-secret" in result:
        raise ValueError("Controller failed to reject untrusted input privately")
    if (
        json.loads(run("flow", "desktop", data='{"op":"invalid"}\n'))["event"]
        != "error"
    ):
        raise ValueError("Desktop accepted an invalid operation")
    print("Isolated helper smoke passed")
