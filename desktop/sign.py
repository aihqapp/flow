"""Sign a *staged* Flow Voice build with this Mac user's development identity.

Build-time only. Never change system trust, TCC or the login keychain.
Only a disposable GitHub-hosted runner scopes its search list for signing.
Do not fall back to a new identity on a signing error.
"""
import contextlib
import fcntl
import os
from pathlib import Path
import re
import secrets
import shlex
import stat
import subprocess
import sys
import tempfile
import time

OPENSSL = "/usr/bin/openssl"
SECURITY = "/usr/bin/security"
CODESIGN = "/usr/bin/codesign"
STATE = Path.home() / "Library/Application Support/aihqapp/Flow Voice Signing"
CHAIN = STATE / "development.keychain-db"
UNLOCK = STATE / "unlock"
PIN = STATE / "certificate.sha1"

# Inner code first. Every helper gets a stable, separate identifier.
PARTS = (
    ("Contents/MacOS/flow", "app.aihq.flow.voice.cli"),
    ("Contents/MacOS/flow-control", "app.aihq.flow.control"),
    ("Contents/MacOS/scrawl-helper", "app.aihq.flow.voice.scrawl-helper"),
    ("Contents/Helpers/Flow Practice.app", "app.aihq.flow.practice"),
    ("Contents/Library/FlowMicrophone.driver", "app.aihq.flow.voice.microphone.driver"),
    ("", "app.aihq.flow.voice"),
)

CERTIFICATE = """[req]
prompt = no
distinguished_name = subject
x509_extensions = usage
[subject]
CN = Flow Voice Local Development
[usage]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
"""


def security(*args):
    # Passwords only travel over stdin. Never echo the security REPL stream.
    line = shlex.join([str(a) for a in args])
    if "\n" in line or "\r" in line:
        raise ValueError("Unsupported keychain path")
    subprocess.run([SECURITY, "-i"], input=(line + "\n").encode(),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)


def create_identity():
    password = secrets.token_hex(32)
    phrase = secrets.token_hex(32)
    with tempfile.TemporaryDirectory(dir=STATE) as scratch:
        work = Path(scratch)
        config, key, cert, archive = (work / name for name in ("cert.cnf", "key", "cert", "id.p12"))
        config.write_text(CERTIFICATE)
        subprocess.run([OPENSSL, "req", "-x509", "-newkey", "rsa:3072", "-days", "3650",
                        "-config", config, "-keyout", key, "-out", cert, "-passout", "stdin"],
                       input=(phrase + "\n").encode(), capture_output=True, check=True)
        subprocess.run([OPENSSL, "pkcs12", "-export", "-in", cert, "-inkey", key,
                        "-out", archive, "-passin", "stdin", "-passout", "stdin"],
                       input=((phrase + "\n") * 2).encode(), capture_output=True, check=True)
        # codesign selects an identity using its certificate's SHA-1 fingerprint.
        fingerprint = subprocess.check_output(
            [OPENSSL, "x509", "-in", cert, "-noout", "-sha1", "-fingerprint"],
            text=True).strip().split("=")[-1].replace(":", "")
        UNLOCK.write_text(password)
        security("create-keychain", "-p", password, CHAIN)
        try:
            CHAIN.chmod(0o600)
            security("import", archive, "-k", CHAIN, "-x", "-P", phrase, "-T", CODESIGN)
            # security(1) requires apple: for /usr/bin/codesign. Limit this
            # to signing keys in the newly created development keychain.
            security("set-key-partition-list", "-S", "apple-tool:,apple:", "-s", "-k", password, CHAIN)
            PIN.write_text(fingerprint)
        finally:
            security("lock-keychain", CHAIN)
    print("Created a local Flow Voice signing identity. Keep its signing folder across builds.")


def private(path, kind):
    info = path.lstat()
    if info.st_uid != os.getuid() or not kind(info.st_mode) or info.st_mode & 0o077:
        raise ValueError(f"Expected a private, user-owned {path.name}")


def check_identity(fingerprint):
    # Do not use -v. A local, self-signed certificate need not be trusted
    # for distribution. Never print certificate details or keychain output.
    def contains(*args):
        result = subprocess.run([SECURITY, *args, CHAIN], capture_output=True, check=True)
        return fingerprint.upper().encode() in result.stdout.upper()

    if not contains("find-identity", "-p", "codesigning"):
        if not contains("find-certificate", "-a", "-Z"):
            raise ValueError("Pinned certificate is missing from the development keychain")
        raise ValueError("Pinned certificate has no matching code-signing identity in the development keychain")


@contextlib.contextmanager
def signing_search():
    # Hosted codesign can fail to resolve an identity that security found
    # in a file outside the user search list. Only change this on GitHub's
    # disposable VM. Continue to pin both the explicit file and fingerprint.
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        yield
        return
    command = [SECURITY, "list-keychains", "-d", "user"]
    previous = shlex.split(subprocess.check_output(command, text=True))
    try:
        subprocess.run([*command, "-s", CHAIN], check=True, capture_output=True)
        yield
    finally:
        subprocess.run([*command, "-s", *previous], check=True, capture_output=True)


@contextlib.contextmanager
def identity(allow_creation):
    STATE.mkdir(parents=True, mode=0o700, exist_ok=True)
    private(STATE, stat.S_ISDIR)
    # Serialize creation, signing and relocking, including concurrent builds.
    descriptor = os.open(STATE, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(descriptor, fcntl.LOCK_EX)
        if not any(path.name != ".DS_Store" for path in STATE.iterdir()):
            if not allow_creation:
                raise ValueError("Missing identity for a previously signed build")
            create_identity()
        for path in (CHAIN, PIN, UNLOCK):
            private(path, stat.S_ISREG)
        fingerprint = PIN.read_text().strip()
        if not re.fullmatch("[0-9A-Fa-f]{40}", fingerprint):
            raise ValueError("Invalid signing certificate fingerprint")
        password = UNLOCK.read_text().strip()
        if not re.fullmatch("[0-9a-f]{64}", password):
            raise ValueError("Invalid signing keychain unlock file")
        security("unlock-keychain", "-p", password, CHAIN)
        try:
            check_identity(fingerprint)
            with signing_search():
                yield fingerprint
        finally:
            security("lock-keychain", CHAIN)
    finally:
        os.close(descriptor)


def previous_requirement(previous):
    # A first transition from ad hoc signing is expected. Later changes to
    # the signer should be an explicit migration, never an accidental reset.
    if not previous.exists():
        return
    details = subprocess.check_output(
        [CODESIGN, "-dr", "-", previous], stderr=subprocess.STDOUT, text=True)
    if re.search(r"^#? ?designated => cdhash ", details, re.MULTILINE):
        print(f"Replacing the ad hoc build at {previous} may require granting permissions once.")
        return
    requirement = re.search(r"^designated => (.+)$", details, re.MULTILINE)
    if not requirement:
        raise ValueError(f"Cannot identify the existing app at {previous}")
    return requirement[1]


def sign_component(target, identifier, fingerprint):
    command = [CODESIGN, "--force", "--timestamp=none", "--sign", fingerprint,
               "--keychain", CHAIN, "--identifier", identifier, target]
    # security can see a just-imported identity before hosted codesign
    # resolves it. Only retry this pre-signing lookup, never a signing or
    # verification error. The keychain and pin stay fixed across attempts.
    for delay in (0, 0.5, 1, 2):
        if delay:
            time.sleep(delay)
            check_identity(fingerprint)
        result = subprocess.run(command, stderr=subprocess.PIPE)
        if not result.returncode:
            return
        if result.stderr.strip() != f"{fingerprint}: no identity found".encode():
            break
    sys.stderr.buffer.write(result.stderr)
    result.check_returncode()


def sign(app, previous, check_cli=False):
    requirements = [previous_requirement(path) for path in previous]
    with identity(allow_creation=not any(requirements)) as fingerprint:
        for relative, identifier in (PARTS[:1] if check_cli else PARTS):
            target = app / relative
            sign_component(target, identifier, fingerprint)
            requirement = f'identifier "{identifier}" and certificate leaf = H"{fingerprint}"'
            subprocess.run([CODESIGN, "--verify", "--strict", "-R=" + requirement, target], check=True)
        if check_cli:
            print("Verified signing with the staged Flow CLI.")
            return
        subprocess.run([CODESIGN, "--verify", "--deep", "--strict", app], check=True)
    for requirement in requirements:
        if requirement and subprocess.run(
                [CODESIGN, "--verify", "--strict", "-R=" + requirement, app],
                capture_output=True).returncode:
            raise ValueError("New app does not match the previous signing identity")


if __name__ == "__main__":
    os.umask(0o077)
    args = sys.argv[1:]
    check_cli = args[:1] == ["--check-cli"]
    if check_cli:
        args = args[1:]
    if not args:
        sys.exit("Usage: desktop/sign.py [--check-cli] <staged app> [previous app ...]")
    try:
        sign(Path(args[0]), map(Path, args[1:]), check_cli)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Flow Voice signing failed ({error}). Check {STATE}. Preserve the original identity.")
