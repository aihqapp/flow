# Flow Voice release readiness

See the [platform verification record](platform-verification.md) for development packages and remaining gaps.

**Current scope** — Flow Voice has a locally signed macOS development app.
[Apple silicon evidence](compatibility.md#evidence-on-apple-silicon) covers
local upgrades and permission retention. Distribution signing, installers
and the release date are [open decisions](roadmap.md#proposed-work).

## What CI checks today

[Check](../.github/workflows/check.yml) runs on pull requests, pushes to
`main` and manual dispatch. It has read-only repository access and publishes
no release. Inspect every job for the revision under review. Rerun any
cancelled job and verify its result before counting it as passed.

The two Mac jobs run in parallel. The required `macOS desktop` check runs
on Ubuntu and passes only when both `macOS builds` and `macOS integration`
succeed.

| Job | Coverage | Remaining boundary |
| --- | --- | --- |
| macOS builds | Rust checks, Swift tests, plan acceptance, local signing and upgrade identity checks for the unified app | Runner identity checks cannot verify user permissions or distribution trust. |
| macOS integration | Staged engine tests with the Swift bridge via `integration/test.sh` | Live microphone and provider checks remain opt-in. |
| Linux runtime | Hex source pin, commit gate self-test, Rust formatting, lint, locked tests and release builds of the helpers | The macOS Swift and AppKit workspace has no Linux desktop bundle. |
| Windows portable tests | Locked MSVC dependency resolution and [standalone tests](../.github/scripts/test-portable.sh) for privacy and shortcut logic | Portable subset only. |
| Windows runtime (x64 and arm64) | Full MSVC helper tests, lint, release builds and isolated smoke | No interactive desktop. |
| Windows voice host and MSIX | x64 staged host, helpers, unsigned package, extraction and temporary test signing on a hosted VM | Requires distribution signing and interactive testing. |
| Linux voice host and package | Ubuntu staged host, Debian package, synthetic revision upgrade, render and purge | X11 and Wayland user sessions still required. |

For a local check, start with [Development](../README.md#development).
Keep [live checks](compatibility.md#live-checks) opt-in. Use disposable
profiles and `app --hidden --no-shortcuts`. Separate synthetic tests from
checks involving a real account, microphone or provider quota.

## What to borrow from Hex

The [pinned version](../integration/source.lock) separates
[macOS](https://github.com/anomalyco/hex/blob/26e54a836bad1398b825bccd436b67eb573004b5/.github/workflows/check-macos.yml),
[Linux](https://github.com/anomalyco/hex/blob/26e54a836bad1398b825bccd436b67eb573004b5/.github/workflows/check-linux.yml)
and [Windows](https://github.com/anomalyco/hex/blob/26e54a836bad1398b825bccd436b67eb573004b5/.github/workflows/check-windows.yml)
checks. Its [desktop builds](https://github.com/anomalyco/hex/blob/26e54a836bad1398b825bccd436b67eb573004b5/.github/workflows/build-desktop.yml)
split Linux and Windows into x64 and Arm64 jobs. Its
[release workflow](https://github.com/anomalyco/hex/blob/26e54a836bad1398b825bccd436b67eb573004b5/.github/workflows/release.yml)
coordinates checks, macOS builds, signing, installers, verification and
publication. Flow maintains its own workflow and signing identities.

## Proposed gates before distributing a build

1. Build from a reviewed commit with the locked Hex source and dependencies.
   Record the commit, pin, platform, architecture and artifact digest.
   Keep signing credentials and personal Google configuration out of PR jobs.
2. Qualify each advertised OS and architecture independently.
   - **macOS** — Sign with a Flow distribution identity, notarize and verify
     the packaged app. Exercise a clean install and an upgrade with existing
     settings, microphone, Accessibility and Google sign-in.
   - **Linux** — Integrate the desktop and controller, then test microphone,
     shortcuts, paste and permissions on each supported display system.
     Install and upgrade a packaged build on a clean supported distribution.
   - **Windows** — Exercise [Job Objects](../src/process.rs),
     [browser transport](../src/computer/browser/pipe.rs) and
     [private files](../src/private_fs.rs) under standard and elevated tokens.
     Require full runtime tests, desktop integration and a signed
     installer that passes clean install, upgrade and uninstall checks.
3. Verify dictation, Ask and supervised Computer Use in the installed package
   without a separate Hex install. Record failures and unsupported capabilities.
4. Promote the exact verified artifacts through an approved release job.
   Retain checksums, notices, test results and the last working package.

## Rollback

Stop promotion of a failed candidate. Check data compatibility before
restoring an earlier package. Preserve user profiles and signing identities.
Revert the change through a PR. For a Hex update, revert the pin, snapshot
and matching patches together using the [adoption guide](../integration/UPSTREAM.md).
Rerun the platform checks and verify the affected upgrade path before resuming.
