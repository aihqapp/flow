"""Export committed source using Git modes even on NTFS."""

from pathlib import Path
import subprocess, hashlib, sys, tarfile, io

dest = Path(sys.argv[1]).resolve()

archive = subprocess.check_output(
    ["git", "-c", "core.autocrlf=false", "archive", "--format=tar", "HEAD:upstream/hex"]
)
with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
    modes, hashes = [], []
    for item in tar:
        if item.isdir():
            continue
        if not item.isfile():
            raise ValueError(item.name)
        if item.mode & 0o100:
            modes.append("./" + item.name)
        hashes.append(
            hashlib.sha256(tar.extractfile(item).read()).hexdigest()
            + "  ./"
            + item.name
        )
    digest = hashlib.sha256(
        "".join(x + "\n" for x in sorted(modes) + sorted(hashes)).encode()
    ).hexdigest()
    if (
        "sha256=" + digest
        not in Path("integration/source.lock").read_text().splitlines()
    ):
        raise ValueError(digest)
    dest.mkdir(parents=True, exist_ok=False)
    tar.extractall(dest, filter="data")
    for row in hashes:
        expected, name = row.split("  ", 1)
        if hashlib.sha256((dest / name).read_bytes()).hexdigest() != expected:
            raise ValueError(f"Export mismatch: {name}")
print(digest, len(hashes), len(list(dest.rglob("*.wav"))))
