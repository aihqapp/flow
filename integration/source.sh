#!/bin/bash
# Materialize only committed upstream inputs. Never run upstream scripts here.
set -euo pipefail
export LC_ALL=C
umask 022
origin=$PWD
cd "$(dirname "$0")/.."
snapshot=upstream/hex
lock=integration/source.lock
paths=(
  .cargo/config.toml
  .github/release/hex.entitlements
  .github/release/install-linux.sh
  .github/release/linux-signing.pub
  Cargo.lock
  Cargo.toml
  LICENSE
  THIRD_PARTY_NOTICES.md
  app
  assets
  build.rs
  clippy.toml
  crates/capture
  crates/capture-core
  crates/console
  crates/router
  ios/HEXMobile/CleanupV3/CleanupV3Engine.swift
  ios/HEXMobile/TranscriptCleanup.swift
  macos
  native
  packaging/linux/icons
  packaging/macos/scrawl-helper-Info.plist
  resources
  scripts/build-app.sh
  scripts/build-hex-microphone-driver.sh
  scripts/file-size-exceptions.txt
  scripts/macos-signing.sh
  site/public/skill.md
  site/src/labs.json
  skills
  src
  tests
)

fail() { echo "Hex snapshot: $*" >&2; exit 1; }

# Include every file, even those ignored by Flow. Git tracks the executable
# bit, but neither directory modes nor timestamps should change the digest.
digest() (
  cd "$1"
  [[ -z $(find . ! -type d ! -type f -print -quit) ]] || fail "unexpected file type"
  {
    find . -type f -perm -0100 | sort
    find . -type f -print0 | xargs -0 shasum -a 256 | sort
  } | shasum -a 256 | cut -d' ' -f1
)

validate_pin() {
  [[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][[:alnum:].-]+)?$ ]] || fail "expected a Hex release tag"
  [[ $commit =~ ^[0-9a-f]{40}$ ]] || fail "expected a full release commit"
}

verify_local() {
  [[ -d $snapshot && ! -L $snapshot && -f $lock && ! -L $lock ]] || fail "missing snapshot or lock"
  tag=$(sed -n 's/^tag=//p' "$lock")
  commit=$(sed -n 's/^commit=//p' "$lock")
  expected=$(sed -n 's/^sha256=//p' "$lock")
  validate_pin
  [[ $expected =~ ^[0-9a-f]{64}$ ]] || fail "invalid digest"
  actual=$(digest "$snapshot")
  [[ $actual == "$expected" ]] || fail "file content, paths or modes differ from $lock"
}

# Do not read the upstream working tree, its index or any local modifications.
export_release() {
  local repo=$1
  [[ $repo == /* ]] || repo="$origin/$repo"
  [[ $(git -C "$repo" rev-parse --verify "refs/tags/$tag^{commit}") == "$commit" ]] ||
    fail "the upstream tag does not resolve to the supplied commit"
  git -C "$repo" ls-tree -r "$commit" -- "${paths[@]}" > "$work/tree"
  awk -F '\t' '
    $1 !~ /^100(644|755) blob / || $2 !~ /^[-a-zA-Z0-9._@+\/]+$/ ||
      $2 ~ /(^|\/)\.\.?($|\/)|(^|\/)\.git(\/|$)|(^|\/)\.env($|\.)/ { exit 1 }
  ' "$work/tree" || fail "review upstream names, symlinks or submodules before importing"
  mkdir "$work/new"
  git -C "$repo" archive --format=tar "$commit" -- "${paths[@]}" | tar -xf - -C "$work/new"
  grep -Fqx "version = \"${tag#v}\"" "$work/new/Cargo.toml" || fail "package version mismatch"
  cut -f2 "$work/tree" | sort > "$work/paths"
  (cd "$work/new" && find . -type f | sed 's,^\./,,' | sort) > "$work/exported"
  cmp "$work/paths" "$work/exported" || fail "incomplete archive"
  # Archive attributes can substitute content or omit inputs. Compare each
  # exported byte stream and executable bit with the committed Git object.
  awk '{print $4, $3}' "$work/tree" | sort | cut -d' ' -f2 > "$work/blobs"
  sed "s,^,$work/new/," "$work/paths" | git hash-object --stdin-paths --no-filters > "$work/actual"
  cmp "$work/blobs" "$work/actual" || fail "archive differs from release blobs"
  awk '$1 == "100755" {print $4}' "$work/tree" | sort > "$work/executable"
  (cd "$work/new" && find . -type f -perm -0100 | sed 's,^\./,,' | sort) > "$work/modes"
  cmp "$work/executable" "$work/modes" || fail "archive changed executable modes"
  actual=$(digest "$work/new")
}

usage() {
  echo "Usage: $0 verify [HEX_CHECKOUT] | paths | refresh HEX_CHECKOUT TAG COMMIT" >&2
  exit 2
}

case ${1:-} in
  paths)
    [[ $# == 1 ]] || usage
    verify_local
    find "$snapshot" -type f -print0
    exit 0 ;;
  verify)
    [[ $# -le 2 ]] || usage
    verify_local
    if [[ $# == 1 ]]; then
      echo "Verified Hex $tag ($commit)"
      exit 0
    fi ;;
  refresh)
    [[ $# == 4 ]] || usage
    verify_local
    tag=$3
    commit=$4
    validate_pin ;;
  *) usage ;;
esac

work=$(mktemp -d upstream/.hex-source.XXXXXXXX)
cleanup() {
  if [[ -d $work/old && ! -e $snapshot ]]; then mv "$work/old" "$snapshot"; fi
  rm -r "$work"
}
trap cleanup EXIT
export_release "$2"
if [[ $1 == verify ]]; then
  [[ $actual == "$expected" ]] || fail "release archive differs from $lock"
  echo "Verified snapshot against upstream Hex $tag ($commit)"
else
  printf 'tag=%s\ncommit=%s\nsha256=%s\n' "$tag" "$commit" "$actual" > "$work/lock"
  mv "$snapshot" "$work/old"
  mv "$work/new" "$snapshot"
  mv "$work/lock" "$lock"
  echo "Imported Hex $tag ($commit). Review the diff and recheck the integration patches."
fi
