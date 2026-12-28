#!/bin/bash
# Exercise the shipping signing step twice with different signed content.
# Never launch these copies or touch the user's privacy database.
set -euo pipefail
cd "$(dirname "$0")/../.."
app=${1:-"${CARGO_TARGET_DIR:-target}/Flow Voice.app"}
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-rebuild.XXXXXXXX")
trap 'rm -r "$work"' EXIT
requirement() {
    local result
    result=$(codesign -d -r- "$1" 2>&1 | sed -n 's/^designated => //p')
    [[ "$result" == *'identifier "'* && "$result" == *'certificate leaf = H"'* ]] || {
        echo "Missing certificate-based designated requirement on $(basename "$1")" >&2
        return 1
    }
    printf '%s\n' "$result"
}
code_hash() {
    codesign -dvvvv "$1" 2>&1 | sed -n 's/^CDHash=//p'
}
codesign --verify --deep --strict "$app"
requirement "$app" >/dev/null
second="$work/Flow Voice.app"
cp -R "$app" "$second"
printf 'rebuild check\n' > "$second/Contents/Resources/changed.txt"
# Change actual helper code as well as the enclosing resource seal.
printf 'int main(void) { return 0; }\n' | xcrun clang -x c - -o "$second/Contents/MacOS/flow"
/usr/bin/python3 desktop/sign.py "$second" "$app"
for part in '' /Contents/MacOS/{flow,flow-control,scrawl-helper} \
    '/Contents/Helpers/Flow Practice.app' /Contents/Library/FlowMicrophone.driver; do
    first_req=$(requirement "$app$part")
    next_req=$(requirement "$second$part")
    codesign --verify --strict -R="$first_req" "$second$part"
    codesign --verify --strict -R="$next_req" "$app$part"
done
for part in '' /Contents/MacOS/flow; do
    test -n "$(code_hash "$second$part")"
    test "$(code_hash "$app$part")" != "$(code_hash "$second$part")"
done
# A different binary from the same signer cannot claim the desktop's identity.
if codesign --verify -R="$(requirement "$app")" "$second/Contents/MacOS/flow" 2>/dev/null; then
    echo 'A helper matched the desktop identity' >&2
    exit 1
fi
# Test missing, unrelated and incomplete identities in a disposable profile.
export HOME="$work/other-home"
state="$HOME/Library/Application Support/aihqapp/Flow Voice Signing"
expect_failure() {
    if /usr/bin/python3 desktop/sign.py "$second" "$app" >"$work/mismatch" 2>&1; then
        echo "Expected signing to fail with $1" >&2
        exit 1
    fi
    grep -q "$1" "$work/mismatch"
}
expect_failure 'Missing identity for a previously signed build'
test ! -e "$state/development.keychain-db"
/usr/bin/python3 desktop/sign.py "$second"
expect_failure 'does not match the previous signing identity'
mv "$state/certificate.sha1" "$work/pin"
printf '%040d' 0 > "$state/certificate.sha1"
chmod 600 "$state/certificate.sha1"
expect_failure 'Pinned certificate is missing'
mv "$work/pin" "$state/certificate.sha1"
mv "$state/unlock" "$work/saved"
expect_failure 'unlock'
test ! -e "$state/unlock"
echo 'Changed app and CLI builds retain distinct, stable signing identities.'
