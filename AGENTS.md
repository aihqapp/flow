# Working on Flow

Read [product decisions and status](docs/roadmap.md) and the
[Hex compatibility record](docs/compatibility.md) before changing the
integration. Keep user decisions, proposed work and observed results separate.
Use [GitHub Issues](https://github.com/aihqapp/flow/issues) for tracked work.

For floating Computer Use, including after compaction, read
[ADR 0002](docs/adr/0002-floating-conversation.md) first. It owns the
decisions, architecture and implementation plan. Resume at the
[current checkpoint](docs/skydive.md#current-checkpoint) and update it
with live evidence. The [Skydive reference](docs/skydive.md) keeps the
demonstrations, research and prototype results separate from Flow behavior.

- One install is a product requirement. Never find or launch a standalone
  Hex app or CLI, edit its data, or depend on the original Flow app. Update
  the verified snapshot only in a dedicated PR using
  [the adoption guide](integration/UPSTREAM.md). Keep integration changes
  in Flow files or patches applied to staging. Check a clean export,
  including the ignored upstream fixture audio.
- Keep Hex-specific transport and schema details in `src/hex.rs` and
  `src/hex/`. During adoption also check the current CLI boundary in
  `desktop/SettingsStore.swift` and `desktop/MacSetup.swift` until that
  adapter is consolidated. Keep CLI calls out of views. Avoid changes to a
  developer's installed Hex app or profile.
- Run the checks in [README.md](README.md#development). Live tests are
  opt-in. They can use a real provider and quota. Use disposable fixtures.
- Never commit credentials, personal audio, provider traces, local paths or
  private source. Record what remains unverified.
- Inspect the target's current GitHub rulesets and branch protection before
  pushing or choosing a merge method. Use a pull request for every change to
  `main`. If rules cannot be verified, pause before proceeding. Obtain
  explicit approval for any specific rule bypass.

## Agent skills

- Split independent files across parallel agents. Assign each file one owner,
  preserve other edits and have the coordinating agent run the integrated checks.
- Use the installed Matt Pocock skills and aih-extensions. Start discovery with
  [the local graph](docs/agents/code-intelligence.md) and confirm matching
  lines and tests. Limit searches to the relevant directories.
- Review the merge-base diff and new files against the originating requirements
  with `code-review`. Use `pr` for the pull request and the
  [release guide](docs/release.md) for platform evidence.

### Issue tracker

Use [GitHub Issues for aihqapp/flow](docs/agents/issue-tracker.md).

### Triage labels

Use [the five default roles](docs/agents/triage-labels.md).

### Domain docs

Use [one product vocabulary](docs/agents/domain.md) and the existing roadmap.
