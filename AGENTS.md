# Working on Flow

Read [product decisions and status](docs/roadmap.md) and the
[Hex compatibility record](docs/compatibility.md) before changing the
integration. Keep user decisions, proposed work and observed results separate.
Use [GitHub Issues](https://github.com/aihqapp/flow/issues) for tracked work.

- Keep Hex-specific transport and schema details in `src/hex.rs` and
  `src/hex/`. Avoid changes to a developer's installed Hex app or profile.
- Run the checks in [README.md](README.md#development). Live tests are
  opt-in. They can use a real provider and quota. Use disposable fixtures.
- Never commit credentials, personal audio, provider traces, local paths or
  private source. Record what remains unverified.
- Inspect the target's current GitHub rulesets and branch protection before
  pushing or choosing a merge method. Use a pull request for every change to
  `main`. If rules cannot be verified, pause before proceeding. Obtain
  explicit approval for any specific rule bypass.
