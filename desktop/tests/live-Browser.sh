#!/bin/bash
# Opt-in browser model and Rust desktop protocol test. Only opens temporary blank tabs.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=14.0
flow=${1:-"${CARGO_TARGET_DIR:-target}/Flow Voice.app/Contents/MacOS/flow"}
test -x "$flow" || { echo "Build Flow Voice or pass the path of its Rust executable" >&2; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-browser-test.XXXXXXXX")
trap 'rm -r "$work"' EXIT
swiftc -swift-version 5 -parse-as-library desktop/{Bridge,Targets,FlowTask,TaskPlan,BrowserReview}.swift \
    desktop/tests/BrowserTests.swift -o "$work/browser-tests"
mkdir "$work/home" "$work/tmp"
/usr/bin/env -i HOME="$work/home" CFFIXED_USER_HOME="$work/home" TMPDIR="$work/tmp" \
    PATH="/usr/bin:/bin:/usr/sbin:/sbin" "$work/browser-tests" "$flow"
