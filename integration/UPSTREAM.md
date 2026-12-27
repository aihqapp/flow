# Updating the Hex desktop source

[Hex](https://github.com/anomalyco/hex) supplies the desktop engine. The
[lock](source.lock) records the release tag, full Git commit and a SHA-256
digest of the selected tree. The initial import is
[v3.9.1](https://github.com/anomalyco/hex/tree/26e54a836bad1398b825bccd436b67eb573004b5).
Keep this tree byte-for-byte identical to the selected upstream files.
Apply Flow patches to a disposable build copy. Never run builds, formatters
or fixture updates in `upstream/hex`.

The [import script](source.sh) lists the inputs. These include Cargo manifests,
the desktop crates, native helpers, macOS packaging inputs, embedded skills,
resources, tests and their fixtures. Rust tests reference two files from
the site and two Swift files from the mobile app. Those four fixtures are
included. The website, mobile apps, release workflows, SDKs and downloaded
models are outside the snapshot. Preserve the [MIT license](../upstream/hex/LICENSE)
and [third-party notices](../upstream/hex/THIRD_PARTY_NOTICES.md) in the bundle.

## Verify

Run from the Flow root using Bash, Git, tar, shasum and standard Unix tools.
The first command checks local bytes, paths and executable bits offline.
The second also compares the release tag, commit and exported files against
an independent local Hex repository with the release tag available.

```sh
integration/source.sh verify
integration/source.sh verify "$HEX_CHECKOUT"
```

The lock detects local drift. Check the full commit against the upstream
release independently before accepting a new pin. Verification does not
authenticate the source of a tag.

## Prepare a dedicated update PR

1. Start from a clean snapshot. Review upstream release notes, changes to
   Cargo dependencies, build scripts, notices and test fixtures. Review the
   import list for new files or retired paths. Keep unrelated changes separate.
2. Set `HEX_CHECKOUT` to the local upstream repository, `TAG` to the release
   tag and `COMMIT` to its independently checked 40-character commit. The
   importer reads committed objects only and refuses to replace a modified
   snapshot.

   ```sh
   integration/source.sh refresh "$HEX_CHECKOUT" "$TAG" "$COMMIT"
   integration/source.sh verify "$HEX_CHECKOUT"
   ```

3. Inspect the imported files, including binaries, licenses and ignored
   paths. Apply the Flow patches in a fresh build copy. Resolve conflicts in
   the patches, keeping upstream bytes intact. Rebuild, run the desktop and
   Rust checks in the [README](../README.md) and record observed compatibility
   and untested paths in the PR.
4. Flow's top-level ignore rules exclude audio. The verified path list
   includes only snapshot files, including the upstream UI sounds and
   synthetic test fixtures. Stage removals and those exact paths from the
   Flow root, then review the staged diff. Stage patch or documentation changes
   separately when applicable.

   ```sh
   set -o pipefail
   # For updates to an already tracked snapshot only
   git add -u -- upstream/hex
   integration/source.sh paths | git add -f --pathspec-from-file=- --pathspec-file-nul
   git add -- integration/source.lock integration/source.sh integration/UPSTREAM.md
   git diff --cached --stat
   ```

5. Verify again in a fresh checkout to catch ignored or altered inputs.
   Follow the repository's branch protection and PR instructions. Include
   the tag, commit, verification results, patch changes and rollback steps.
   To roll back, revert the update together with any matching patch changes
   through a PR and rerun verification.
