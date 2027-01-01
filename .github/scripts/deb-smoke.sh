#!/usr/bin/env bash
# Only on a fresh hosted runner. Exercise maintainer metadata and paths.
set -euo pipefail
[[ $# == 1 && "${RUNNER_ENVIRONMENT:-}" == github-hosted ]]
if dpkg-query -W flow-voice; then exit 1; fi
pkg=$(realpath "$1")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work/home" FLOW_ENGINE_DIR="$work/home/engine" FLOW_DATA_DIR="$work/home/data"
mkdir -m700 "$HOME"
# A synthetic older revision of the same payload tests dpkg upgrade mechanics.
dpkg-deb --raw-extract "$pkg" "$work/prior"
sed -i '/^Version: /s/$/~test1/' "$work/prior/DEBIAN/control"
dpkg-deb --build --root-owner-group "$work/prior" "$work/prior.deb"
sudo apt-get install -y "$work/prior.deb"
mkdir -p -m700 "$FLOW_ENGINE_DIR"
printf 'synthetic' > "$FLOW_ENGINE_DIR/probe"
sudo dpkg -i "$pkg"
test "$(dpkg-query -W -f='${Version}' flow-voice)" = "$(dpkg-deb -f "$pkg" Version)"
test "$(cat "$FLOW_ENGINE_DIR/probe")" = synthetic
/usr/bin/flow --help
xvfb-run -a /usr/bin/FlowVoice app -- --snap "$work/flow.png" --scene commands
test -s "$work/flow.png"
sudo dpkg --purge flow-voice
test ! -e /usr/lib/flow-voice/FlowVoice
test ! -L /usr/bin/flow
test "$(cat "$FLOW_ENGINE_DIR/probe")" = synthetic
