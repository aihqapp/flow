#!/bin/bash
# Opt-in browser and desktop bridge test. Only disposable tabs and loopback pages.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=14.0
flow=${1:-"${CARGO_TARGET_DIR:-target}/Flow Voice.app/Contents/MacOS/flow"}
test -x "$flow" || { echo "Build Flow Voice or pass the path of its Rust executable" >&2; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-browser-test.XXXXXXXX")
trap 'rm -r "$work"' EXIT
flags=(-swift-version 5 -parse-as-library)
if [[ ${FLOW_COMPUTER_PLANS:-0} == 1 ]]; then
    flags+=(-D FLOW_COMPUTER_PLANS)
fi
swiftc "${flags[@]}" desktop/{Bridge,AIProvider,Targets,FlowTask,TaskPlan,Design,AskMarkdown,AskSpeaker,Grill,VoiceReply,ConversationMic,VoiceModel,BrowserReview}.swift \
    desktop/tests/BrowserTests.swift -o "$work/browser-tests"
mkdir "$work/home" "$work/tmp"
if [[ ${FLOW_COMPUTER_PLANS:-0} == 1 ]]; then
    /usr/bin/env -i HOME="$work/home" CFFIXED_USER_HOME="$work/home" TMPDIR="$work/tmp" \
        PATH="/usr/bin:/bin:/usr/sbin:/sbin" /usr/bin/python3 - "$work/browser-tests" "$flow" <<'PY'
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import subprocess, sys, threading

visits = []
class Pages(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path not in ["/first", "/second"]:
            self.send_error(404)
            return
        visits.append(self.path)
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<main>Browser test page</main>")
    def log_message(self, *_):
        pass

with ThreadingHTTPServer(("127.0.0.1", 0), Pages) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    subprocess.run([*sys.argv[1:], str(server.server_port)], check=True, timeout=60)
    if visits != ["/first", "/second"]:
        raise SystemExit("Expected one visit to each page in order")
PY
    exit
fi
/usr/bin/env -i HOME="$work/home" CFFIXED_USER_HOME="$work/home" TMPDIR="$work/tmp" \
    PATH="/usr/bin:/bin:/usr/sbin:/sbin" "$work/browser-tests" "$flow"
