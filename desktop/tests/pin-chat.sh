#!/bin/bash
# Opt-in on an unlocked Mac with Accessibility access. Leave the keyboard
# and mouse alone during the test. Pass native or chrome to run just one.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=14.0
case "${1:-all}" in
    all) set -- native chrome ;;
    native|chrome) ;;
    *) echo "Usage: $0 [native|chrome]" >&2; exit 2 ;;
esac
umask 077
ulimit -c 0
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-pin-chat.XXXXXXXX")
trap 'rm -r "$work"' EXIT
swiftc -swift-version 5 -parse-as-library desktop/DictationPin.swift desktop/tests/PinChatTest.swift -o "$work/test"
for editor in Chat Other; do
    contents="$work/$editor.app/Contents"
    mkdir -p "$contents/MacOS"
    cp "$work/test" "$contents/MacOS/$editor"
    cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>$editor</string>
<key>CFBundleIdentifier</key><string>app.aihq.flow.test.$editor</string>
<key>CFBundleName</key><string>Pin $editor</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
done
cat > "$work/chat.html" <<'HTML'
<!doctype html><title>Pin test chat</title>
<div id="chat" role="textbox" aria-label="Message" aria-multiline="true"
     contenteditable="true" autofocus style="height:120px;border:1px solid"><p><br></p></div>
<script>
const composer = document.getElementById("chat");
let opened = false;
const check = setInterval(() => {
    if (document.hasFocus()) composer.focus();
    if (!opened && document.hasFocus() && composer.innerText.trim() === "first second third") {
        opened = true;
        window.open("second.html", "second", "popup,width=500,height=370");
    }
    if (composer.innerText.trim() === "first second third fourth") {
        clearInterval(check);
        // A single-page chat switch can reuse the same editor node.
        setTimeout(() => {
            history.replaceState(null, "", "#different-chat");
            document.title = "Switched conversation";
            setTimeout(() => location.replace("next.html"), 2100);
        }, 1200);
    }
}, 100);
</script>
HTML
cat > "$work/second.html" <<'HTML'
<!doctype html><title>Pin other window</title>
<div role="textbox" aria-multiline="true" contenteditable="true" autofocus>untouched</div>
HTML
cat > "$work/next.html" <<'HTML'
<!doctype html><title>Pin second chat</title>
<div role="textbox" aria-multiline="true" contenteditable="true" autofocus>untouched</div>
HTML
for mode in "$@"; do
    "$work/test" "$work" "$mode"
done
