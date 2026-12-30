"""Sign a test copy with separate credentials without changing the account's home."""
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import sign

if __name__ == "__main__":
    os.umask(0o077)
    args = sys.argv[1:]
    probe = args[:1] == ["--probe"]
    folder, staged, *previous = args[1:] if probe else args
    # Keep security and codesign in the same user session. Redirect only the
    # test process's signing files. The normal build exposes no signer override.
    sign.STATE = Path(folder)
    for name in ("CHAIN", "PIN", "UNLOCK"):
        setattr(sign, name, sign.STATE / getattr(sign, name).name)
    sign.sign(Path(staged), map(Path, previous), check_cli=probe)
