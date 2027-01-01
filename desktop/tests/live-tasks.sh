#!/bin/bash
# Opt in on an unlocked Mac with Accessibility permission. Run desktop/build.sh first.
set -euo pipefail
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=14.0
app=$(cd "${CARGO_TARGET_DIR:-target}/Flow Voice.app" && pwd -P)
codesign --verify --deep --strict "$app"
test -x "$app/Contents/MacOS/flow-control" || { echo "Rebuild with desktop/build.sh" >&2; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-live.XXXXXXXX")
export FLOW_DATA_DIR="$work/data"
trap 'rm -r "$work"' EXIT
# A command-line executable uses its directory as Bundle.main.bundleURL.
ln -s "$app/Contents" "$work/Contents"
flags=(-swift-version 5 -parse-as-library)
source desktop/tests/voice-sources.sh
swiftc "${flags[@]}" "${voice_sources[@]}" \
    desktop/tests/LiveTasks.swift -o "$work/live-tasks"
# The plan smoke test is offline and scoped to a fresh Practice child.
[[ ${FLOW_TEST_CODEX:-0} != 1 ]] || { echo "This plan check is offline only." >&2; exit 1; }
swiftc "${flags[@]}" desktop/tests/PracticeAXTests.swift -o "$work/ax-practice"
mkdir "$work/home" "$work/tmp"
export HOME="$work/home" CFFIXED_USER_HOME="$work/home" TMPDIR="$work/tmp"
export FLOW_ENGINE_DIR="$work/engine"
# Detect the default CLI, but guarantee that even a regression cannot
# launch an installed provider or spend quota.
mkdir -p "$work/bin"
cat > "$work/bin/codex" <<'EOF'
#!/bin/sh
touch "$HOME/provider-called"
exit 1
EOF
chmod 700 "$work/bin/codex"
export PATH="$work/bin:/usr/bin:/bin:/usr/sbin:/sbin"
"$work/ax-practice" "$app/Contents/Helpers/Flow Practice.app/Contents/MacOS/FlowPractice"
"$work/live-tasks"
test ! -e "$HOME/provider-called"
swiftc "${flags[@]}" desktop/tests/InputFixture.swift -o "$work/FlowInputTest"
swiftc "${flags[@]}" desktop/DictationPin.swift desktop/tests/PinTest.swift -o "$work/pin-test"
"$work/pin-test" "$app/Contents/Helpers/Flow Practice.app/Contents/MacOS/FlowPractice" "$work/FlowInputTest"
