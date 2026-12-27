#!/usr/bin/env bash
# Compile real modules separately until the runtime has Windows process and file adapters.
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for module in privacy shortcut; do
    rustc +stable --edition=2024 --test "src/$module.rs" -o "$work/$module.exe"
    "$work/$module.exe"
done
