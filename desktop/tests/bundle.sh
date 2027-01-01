#!/bin/bash
# Offline acceptance check. Never consult an existing profile, model or install.
set -euo pipefail
app=$1
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-bundle.XXXXXXXX")
trap 'rm -r "$work"' EXIT
export PATH=/usr/bin:/bin:/usr/sbin:/sbin HOME="$work" CFFIXED_USER_HOME="$work"
export FLOW_ENGINE_DIR="$work/engine" FLOW_DATA_DIR="$work/data"
export HEX_APPLICATION_SUPPORT_DIR="$work/other-install"
bin="$app/Contents/MacOS"
for exe in FlowVoice flow flow-control scrawl-helper; do test -x "$bin/$exe"; done
test ! -e "$bin/hex"
test ! -e "$app/Contents/Helpers/Hex.app"
test -d "$app/Contents/Library/FlowMicrophone.driver"
test -s "$app/Contents/Resources/Hex-LICENSE"
test -s "$app/Contents/Resources/THIRD_PARTY_NOTICES.md"
for notice in LICENSE NOTICE CMUDICT-LICENSE; do
    cmp "$app/Contents/Resources/Kanti/$notice" "$(dirname "$0")/../kanti/$notice"
done
plist="$app/Contents/Info.plist"
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = app.aihq.flow.voice
test "$(plutil -extract CFBundleExecutable raw "$plist")" = FlowVoice
pin=$(sed -n 's/^commit=//p' "$app/Contents/Resources/source.lock")
# Refuse a bundle that cannot isolate the test listener from the user's shortcuts.
"$bin/FlowVoice" app --no-shortcuts --help >/dev/null
version=$("$bin/FlowVoice" --version)
[[ $version == *"updates off"* && $version == *"$pin" ]]
test "$("$bin/FlowVoice" labs link live-text)" = flow-voice://labs/live-text
"$bin/FlowVoice" meetings list --json > "$work/meetings.json"
/usr/bin/python3 -c 'import json,sys; assert json.load(sys.stdin)["meetings"] == []' < "$work/meetings.json"
test ! -e "$HEX_APPLICATION_SUPPORT_DIR"
# Fresh profiles start with playback and actions. Explicit choices must
# survive a new process, even when the rest of Labs is at defaults.
history_options() {
    "$bin/FlowVoice" labs list | awk -v expected="$1" '
      $1 == "keep-recordings" || $1 == "history-actions" { if ($2 == expected) n++ }
      END {if(n != 2) {print "Expected both History options " expected; exit 1}}'
}
history_options on
printf '%s\n' '{"labs.keep_recordings":false,"labs.history_actions":false}' |
    "$bin/FlowVoice" settings apply - --json >/dev/null
history_options off
test ! -e "$HEX_APPLICATION_SUPPORT_DIR"
if FLOW_ENGINE_DIR=relative "$bin/FlowVoice" --version >/dev/null 2>&1; then exit 1; fi
# The linker must retain both sides of the UI bridge after release stripping.
strings "$bin/FlowVoice" > "$work/strings"
grep -q 'nav-flow-ask' "$work/strings"
grep -q 'nav-flow-computer-use' "$work/strings"
grep -q 'FlowWorkspace' "$work/strings"
grep -Fq 'Start on desktop' "$work/strings"
grep -Fq 'Reviewed task editor' "$work/strings"
grep -Fq 'flow-hud-pin' "$work/strings"
grep -Fq 'Stream spoken replies' "$work/strings"
# Check the signed app, helper and controller together. No target is
# opened and the controller receives neither a descriptor nor input.
grep -Fq 'Approve each action' "$work/strings"
if grep -Fq 'Use classic controls for this task' "$work/strings"; then
    echo "Unexpected Classic task selector in the planned workspace" >&2
    exit 1
fi
printf '%s\n' '{"op":"start"}' | "$bin/flow" desktop --plans-only |
    /usr/bin/python3 -c 'import json,sys
event = json.load(sys.stdin)
if event.get("event") != "error" or event.get("text") != "Invalid v2 task.":
    sys.exit("Planned helper did not reject an unversioned task")'
if "$bin/flow-control" --interrupt-fd </dev/null 2>"$work/controller"; then
    echo "Controller accepted a missing interrupt channel" >&2
    exit 1
fi
grep -Fq 'Missing revocation channel' "$work/controller"
echo "Verified the plan-only workspace, task decoder and interruptible controller"
echo "Verified integrated Flow Voice, Labs, Meetings and workspace"
