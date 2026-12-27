# Finding Flow code

Start with a narrow symbol search. Read the matching lines and tests before
changing behavior. The optional graph indexes tracked Flow code in the current
checkout. Its database and registry stay in the ignored `.code-review-graph/`
directory. No daemon or embedding service is needed.

From the repository root, use `scripts/graph build -q` on first use, after a
branch switch, or after changing exclusions. For ordinary edits run
`scripts/graph update -q`. Compare `built_at_commit` with `current_sha` in
`scripts/graph status --json` and check `git status --short` for local edits.

```sh
scripts/graph search VoiceModel --limit 3 | jq -r '.results[] | [.name, .file_path, .line_start] | @tsv'
scripts/graph query callers_of desktopEnvironment | jq -r '.results[] | .qualified_name'
scripts/graph impact --files desktop/Bridge.swift --depth 1 --max-results 5
```

For untracked files, patches, and native bridge calls, confirm with `rg` in
`src desktop integration tests`. Search `upstream/hex` separately for an
upstream question. A missing graph result does not prove a symbol is unused.

The wrapper runs offline. On a new machine with uv, warm the cache once
with `uvx --python 3.13 --from code-review-graph==2.3.9 code-review-graph --help`.
If uv is unavailable, use `rg` directly.
