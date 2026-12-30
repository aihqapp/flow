#!/bin/bash
# Build the pinned CPU implementation once per isolated workspace.
set -euo pipefail
out=$(cd "$1" && pwd -P)
cd "$(dirname "$0")"
shasum -a 256 -c SHA256SUMS >/dev/null
for unit in kt g2p; do
    xcrun clang -O3 -std=c99 -ffp-contract=off -Iengine '-DKT_WEIGHTS="kt_weights.h"' \
        -c "engine/$unit.c" -o "$out/$unit.o"
done
xcrun libtool -static -o "$out/libkanti.a" "$out/kt.o" "$out/g2p.o"
