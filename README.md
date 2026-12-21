# LM Resizer

[Français](README.fr.md) · [Two-page overview (PDF)](docs/plaquette/lm-resizer.en.pdf)

Coding agents read long command outputs, and every line takes up tokens. LM Resizer shows them a shorter version and keeps the original on your computer, one command away.

It is a small program that runs locally. It needs no account and no language model.

![LM Resizer recognizes the format of an output, groups what repeats, keeps the exceptions and preserves the original: 240 jobs as JSON go from 12,735 to 1,340 tokens](docs/plaquette/lm-resizer.en.webp)

## Before and after

A command returns 240 jobs as JSON. Your agent would have to read 240 blocks like this one:

~~~json
  {
    "id": "JOB-0000",
    "status": "ok",
    "region": "eu-west",
    "duration_ms": 42,
    "retries": 0,
    "message": "completed normally"
  },
~~~

With LM Resizer, it reads this instead (excerpt, `…` marks the lines cut from this page). To replay it, run the command from a clone of this repository:

~~~console
$ lm-resizer tool-output --command 'curl -s https://api.example.test/jobs' --input fixtures/json-synthetic/json-jobs.txt
…
# every row: region=eu-west
# default: status=ok duration_ms=42 retries=0 message="completed normally"
# rows: id
JOB-0000
JOB-0001
…
JOB-0167 status=failed duration_ms=9876 retries=3 message="E_BILLING_7391 invoice rejected"
…
JOB-0239
~~~

The output goes from 12,735 tokens to 1,340, and the only failed job stands out. The original can still be read, byte for byte.

These jobs are sample data that suits the tool well. On real outputs, the savings vary:

| Output | Tokens before | Tokens after |
|---|---:|---:|
| [`cargo metadata`](fixtures/json-real/cargo-metadata.json) | 9,075 | 3,322 |
| [List of tags from the GitHub API](fixtures/json-real/github-tags.json) | 1,585 | 967 |
| [`cargo test` with a failure](bench/corpus/cargo_fail.txt) | 792 | 792 |

Test results are left whole on purpose. Tokens are counted with `o200k_base`, and our tests replay every figure on this page.

## Install

Linux x86_64 and macOS (needs `openssl`):

~~~bash
curl -fsSL https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.11/install.sh -o install.sh && sh install.sh
~~~

Windows x86_64, in PowerShell:

~~~powershell
irm https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.11/install.ps1 | iex
~~~

The installer checks the signature, the SHA-256 and the version before it installs anything. On Linux and macOS, add `~/.local/bin` to your PATH if it is not there yet. All files are on the [release page](https://github.com/phuetz/lm-resizer/releases/tag/v0.2.11).

To build from source, you need [Rust](https://rustup.rs) 1.91 or newer and a C/C++ compiler:

~~~bash
cargo install --locked --git https://github.com/phuetz/lm-resizer lm-resizer
~~~

The guide covers the [tools to install first on Linux, macOS and Windows](docs/GUIDE.md#install-from-source).

## Use

| Command | What it does |
|---|---|
| `lm-resizer exec -- git log -20` | Runs the command and shows the short version |
| `lm-resizer tee list` | Lists the saved originals |
| `lm-resizer tee read <id>` | Shows an original in full |
| `lm-resizer gain` | Shows what you have saved so far |

`exec` returns the same exit code as the command it runs.

## Connect your agent

From your project folder, for Claude Code:

~~~bash
lm-resizer init --client claude --project-dir .
~~~

Simple commands such as `git log -20` then go through LM Resizer automatically. Combined commands (pipes, redirects) and test runs are left alone. Replace `claude` with `codex`, `gemini`, `copilot` or `cursor` for another agent.

If your agent already has a settings file, `init` stops without changing it. The `--force` option replaces the whole file, so back it up first.

To remove it:

~~~bash
lm-resizer uninstall-hooks --client claude --project-dir .
~~~

If you have permission rules for some commands, read [how they apply once a command is wrapped](docs/CLAUDE_CODEX.md). LM Resizer can also run as an MCP server: `lm-resizer install --client claude`.

## Limits

- **Some outputs do not shrink.** Short or irregular outputs often stay as they are.
- **A short version can leave out a detail.** For a security check or a subtle bug, read the original.
- **Your bill may not drop by as much.** We measured command outputs, not whole agent sessions.

## Learn more

[Full guide](docs/GUIDE.md) · [FAQ](docs/FAQ.md) · [Known limits](docs/KNOWN-MISSES.md) · [All commands (French)](docs/CLI-REFERENCE.md) · [Windows (French)](docs/WINDOWS.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md)

Apache-2.0 license. [Credits](THIRD-PARTY-NOTICES).
