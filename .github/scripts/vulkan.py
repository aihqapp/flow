"""Extract just the pinned Windows compiler, headers and import library."""

from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import subprocess
import sys

# Byte ranges for the embedded 7-Zip archives in this exact LunarG installer.
# Never execute the installer or change the runner's system-wide SDK.
image = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(image).hexdigest() != "05b984f7279c82b5e4cee9db326ade1f759230fa07a37f5f1f486f158f3a4102":
    raise ValueError("Unexpected Vulkan SDK installer")
dest = Path(sys.argv[2]).resolve()
dest.mkdir()
with TemporaryDirectory() as tmp:
    for start, size, files in [
        (34778972, 171067028, ["Bin/glslc.exe"]),
        (251802071, 2016613, ["Include"]),
        (253818724, 22927079, ["Lib/vulkan-1.lib", "Lib/cmake"]),
    ]:
        archive = Path(tmp) / "tools.7z"
        archive.write_bytes(image[start:start + size])
        subprocess.run(["7z", "x", archive, *files, "-o" + str(dest)], check=True)
subprocess.run([dest / "Bin/glslc.exe", "--version"], check=True)
