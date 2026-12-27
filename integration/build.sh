#!/bin/bash
# Rune owns the event loop. Link the Flow workspace into that same executable.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$1
export CARGO_TARGET_DIR=$2
export MACOSX_DEPLOYMENT_TARGET=15.0 HEX_LOCAL_BUILD=1
unset HEX_TEST_BUILD HEX_VERSION HEX_BUILD_CHANNEL
HEX_COMMIT=$(sed -n 's/^commit=//p' integration/source.lock)
export HEX_COMMIT SCRAWL_HELPER_PLIST="$stage/packaging/macos/scrawl-helper-Info.plist"
obj="$stage/FlowWorkspace.o"
swiftc -swift-version 5 -parse-as-library -O -whole-module-optimization \
    -emit-object -module-name FlowWorkspace desktop/*.swift -o "$obj"
cd "$stage"
# Swift's generated autolink directives resolve against the active toolchain.
swift_lib=$(cd "$(dirname "$(xcrun --find swiftc)")/../lib/swift/macosx" && pwd -P)
cargo rustc --locked --release --bin hex -- -C "link-arg=$obj" -L "native=$swift_lib"
