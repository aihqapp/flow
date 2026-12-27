# Flow

Flow is a Rust command-line companion for [Hex desktop](https://github.com/anomalyco/hex).
Use speech to ask a question in a specific Git checkout or try a Computer Use
command in a simulated window. Hex stays installed and updates independently.

| Path | What works today |
|---|---|
| **Dictation** | Keep using Hex's own shortcuts, models, settings, Labs and Meetings. Flow requests a separate transcript only when invoked. |
| **Ask** | Ask Codex one question in a trusted checkout. The selected subdirectory, local instructions, skills and uncommitted files are available to the agent. |
| **Computer Use** | Review and approve one simulated blue-button click. No application or physical pointer is controlled. |

This is an early integration trial. The [project map](docs/roadmap.md)
distinguishes the implemented commands from planned features.

## Try it on macOS

Install stable Rust, Git and Hex desktop with a downloaded speech model.
Start Hex and put its matching `hex` CLI on your PATH. Ask also requires
an authenticated `codex` CLI. See [tested versions](docs/compatibility.md).

```sh
git clone https://github.com/aihqapp/flow.git
cd flow
cargo build --locked
./target/debug/flow doctor
```

**Ask about this checkout.** Read the project first. Only pass
`--trust-repo` for a directory whose files and instructions you trust.

```sh
./target/debug/flow ask --repo . --trust-repo --voice
```

For example, ask “Where does Flow prevent a second click?” Press Enter to
finish. Review the transcript and type `send` followed by the displayed
code. Anything else cancels. Select a subproject with `--repo path/to/subproject`.

**Try Computer Use.**

```sh
./target/debug/flow computer --voice
```

Say “Click the blue button.” Press Enter, check the target and type
`approve` followed by the fresh code. The simulated click count should be
one. This is the only supported command. Use Ctrl+C to stop, or type
`cancel` and press Enter while recording. Recordings time out at 90 seconds.

**Other inputs.** Pick exactly one of `--voice`, `--audio` or `--text`.

```sh
./target/debug/flow computer --audio /path/to/command.wav
./target/debug/flow computer --text "Click the blue button"
./target/debug/flow ask --repo . --trust-repo --text "How is the Hex capture cancelled?"
```

`--audio` uses Hex's file transcription command. `--text` skips speech.
A typed Ask goes straight to Codex. Avoid sensitive command-line arguments,
which may appear in shell history or process listings.

## Data and permissions

- `doctor` checks the local desktop and CLI without recording. Live capture
  uses Hex's authenticated loopback interface. Flow never edits Hex settings
  or reads its history or meeting transcripts. Check Hex's own retention
  settings before recording.
- Ask sends the question and potentially relevant files to the configured
  Codex provider. It requests a read-only, ephemeral CLI run with approvals,
  web search, apps, plugins and hooks disabled. Project instructions and
  skills still matter. This does not limit every read to the selected folder
  or guarantee provider-side deletion.
- Flow shows transcripts and answers in the terminal. Temporary Ask files
  are removed on normal completion. A fresh confirmation code guards against
  queued input. It does not authenticate the person at the terminal.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The default suite uses fixtures and a loopback test server. For a real
Hex and Codex trial using synthetic speech, follow the
[compatibility procedure](docs/compatibility.md). Current platform code
uses Unix process groups and file identities. Windows support is pending.
