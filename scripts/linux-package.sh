#!/usr/bin/env bash
# Build an unsigned development package from an already staged Flow build.
set -euo pipefail
if [[ $# != 3 ]]; then
  echo "usage: $0 FlowVoice flow flow-control" >&2
  exit 2
fi
host=$(realpath "$1")
helper=$(realpath "$2")
controller=$(realpath "$3")
cd "$(dirname "$0")/.."
arch=$(dpkg --print-architecture)
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
mkdir -p target
out="$PWD/target/flow-voice_${version}_${arch}.deb"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
root="$work/package"
bin="$root/usr/lib/flow-voice"
id=app.aihq.flow.voice
install -d "$bin" "$root/usr/bin" "$root/usr/share/applications" "$root/DEBIAN"
install -m755 "$host" "$bin/FlowVoice"
install -m755 "$helper" "$bin/flow"
install -m755 "$controller" "$bin/flow-control"
for name in flow FlowVoice; do
  ln -s "../lib/flow-voice/$name" "$root/usr/bin/$name"
done
for size in 16 24 32 48 64 128 256 512; do
  sub="hicolor/${size}x${size}/apps"
  install -Dm644 "upstream/hex/packaging/linux/icons/$sub/anomaly.hex.png" "$root/usr/share/icons/$sub/$id.png"
done
install -Dm644 upstream/hex/LICENSE "$root/usr/share/doc/flow-voice/copyright"
install -m644 upstream/hex/THIRD_PARTY_NOTICES.md "$root/usr/share/doc/flow-voice/"
entry="$root/usr/share/applications/$id.desktop"
cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=Flow Voice
Comment=Voice dictation
Exec=/usr/lib/flow-voice/FlowVoice app
Icon=$id
StartupWMClass=$id
Terminal=false
Categories=Utility;Accessibility;
X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2
EOF
desktop-file-validate "$entry"

# Resolve the actual native link set for this CPU and distro. Missing libraries
# or missing Debian dependency metadata must fail the package job.
cd "$work"
mkdir debian
cat > debian/control <<EOF
Source: flow-voice
Section: utils
Priority: optional
Maintainer: Flow contributors <noreply@github.com>

Package: flow-voice
Architecture: any
Description: Flow Voice desktop development build
EOF
shlibs=$(dpkg-shlibdeps -O "$bin/FlowVoice" "$bin/flow" "$bin/flow-control")
deps=${shlibs#shlibs:Depends=}
[[ -n "$deps" && "$deps" != "$shlibs" ]]
cat > "$root/DEBIAN/control" <<EOF
Package: flow-voice
Version: $version
Architecture: $arch
Maintainer: Flow contributors <noreply@github.com>
Depends: $deps, wl-clipboard, xdg-utils
Recommends: xdg-desktop-portal, wtype, libglib2.0-bin
Description: Flow Voice desktop development build
EOF
dpkg-deb --build --root-owner-group "$root" "$out"
dpkg-deb --info "$out"
dpkg-deb --extract "$out" smoke
export HOME="$work/home" FLOW_ENGINE_DIR="$work/home/engine" FLOW_DATA_DIR="$work/home/data"
mkdir -m700 "$HOME"
for exe in usr/bin/flow usr/bin/FlowVoice usr/lib/flow-voice/flow-control; do
  cmp "smoke/$exe" "$bin/${exe##*/}"
done
smoke/usr/bin/flow --help
smoke/usr/bin/FlowVoice --help
sha256sum "$out"
