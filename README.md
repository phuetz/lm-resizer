# LM Resizer

LM Resizer is a local Rust CLI that reduces noisy command output before it enters an AI agent's context. It runs commands, builds compact views of supported output and stores the original bytes for later retrieval. It also offers MCP tools and an HTTP proxy. The CLI works without an account or a language model.

**Release candidate 0.2.7, unpublished.** The prebuilt installation below becomes usable after the maintainer configures the signing key and publishes the signed artifacts. The fresh-install target is under five minutes with a prebuilt binary; this duration has not been verified on a clean machine. Source compilation needs the prerequisites listed below and can take longer. Windows validation and a complete suite in an environment permitting local sockets remain pending.

[Français](README.fr.md) · [CLI reference](docs/CLI-REFERENCE.md) · [Publication gates](docs/PUBLICATION.md)

## Install

Prebuilt binary for Linux and macOS:

~~~sh
curl -fsSL https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.7/install.sh -o install.sh && sh install.sh
export PATH="$HOME/.local/bin:$PATH"
lm-resizer --version
~~~

Windows PowerShell:

~~~powershell
irm https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.7/install.ps1 | iex
~~~

The installer verifies the archive's signature with the maintainer's key written in the installer (`openssl` is needed on Linux and macOS), then its SHA-256 checksum and binary version, before placing `lm-resizer` in `~/.local/bin` by default. The checksum alone, served by the same release as the archive, would not detect a replaced archive. Prepared platforms are Linux x86_64, macOS x86_64/arm64 and Windows x86_64.

On Linux and macOS the installer prints the line to add when `~/.local/bin` is not on your `PATH`; to make it permanent in Bash, run `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc` (use `~/.zshrc` for zsh) and open a new terminal. The Windows installer updates the user `PATH`. `LM_RESIZER_INSTALL_DIR` selects another destination. To uninstall a prebuilt binary, remove it from that destination. [Windows: TLS fallback, PowerShell 5.1 and byte-exact recovery](docs/WINDOWS.md).

## Reproduce a measured example

From this checkout, with Python available for the demonstration only:

~~~bash
python3 scripts/demo.py
~~~

For a locally built CLI:

~~~bash
cargo build --locked
python3 scripts/demo.py target/debug/lm-resizer
~~~

On Windows, use `python` and `target/debug/lm-resizer.exe`. The script uses an isolated temporary state directory and removes it afterward. It processes the synthetic `fixtures/json-synthetic/json-jobs.txt`, retrieves the original using `tee read`, compares every byte and verifies that a failing command retains its diagnostic and exit code.

Measured with the command above: **36751 → 2700 bytes**, **12735 → 1340 tokens**, `tiktoken-rs/o200k_base`, `token_count_method: exact`. Recovery is byte-for-byte identical; the failure returns **7**. These numbers apply only to this fixture, not to arbitrary projects or API bills.

## Use it

~~~bash
lm-resizer exec -- echo hello
lm-resizer exec -- git log -20
lm-resizer stats --json
lm-resizer tee list
~~~

On Windows, the first command is `lm-resizer exec -- cmd.exe /d /c echo hello`. Wrapped programs must be installed. An absent program returns **127**. `exec` runs a command; `tool-output --command` describes an already captured output and does not run that command.

## Recover the exact output

Read an identifier from the output, the JSON `tee_hint`, or `tee list`, then run `lm-resizer tee read <id>`. A JSON hint looks like `[raw: 5891b5b522d5]`; archives use `.log`. `lm-resizer --version` reports `lm-resizer 0.2.7`.

Default capture uses a shared pipe. Separate-stream modes (`--stream`, `--raw-on-failure`) preserve each stream's bytes and order but cannot guarantee chronology between streams. For a short failure, the displayed body stays raw and the process exit code remains unchanged. JSON carries provenance in `streams`; streaming mode does not repeat output already displayed. The archive contains only producer bytes.

CCR means Compress-Cache-Retrieve: a separate content store addressed by keys, with a default lifetime of **30 minutes**. Tee archives have their own retention policy; see [recovery](docs/CLI-REFERENCE.md).

## Integrations and limits

Start with the CLI. MCP exposes tools to a compatible client; `install-hooks` writes agent guidance; `init-native-hooks` installs optional automatic hooks. See [agent integrations](docs/CLAUDE_CODEX.md) and [security](SECURITY.md), including permission rules for wrapped commands. These integrations write configuration only when requested.

Recognized test runners return their complete body on success and failure. Explicit `err`, `test` and `summary` views can omit lines; inspect the archive when complete evidence matters. Diagnostic recognition is heuristic and cannot recognize every possible failure message. Short or irregular output may not shrink. `bytes_saved` and `tokens_saved` are signed, so growth is visible.

Counts over **2 MiB**, or an unbroken sequence longer than **64 KiB**, may use a declared estimate instead of BPE counting. The reference tokenizer does not measure another provider's tokenizer or billing. HTTP proxy transformations, optional model downloads and configurable filters require separate review for your use case. [Known limits](docs/KNOWN-MISSES.md) · [metric definitions](docs/TOKEN-STATISTICS.md).

Historical benchmark results remain in the repository as dated evidence. Some original corpora are excluded from the public tree; they are not a current reproducible performance claim.

## Install from source

The CLI requires Rust **1.91 or newer**; `rust-toolchain.toml` pins **1.95.0** with rustfmt and clippy. Use official rustup when the distribution compiler is older.

Install these system prerequisites before Rust:

- **Debian 13 / Ubuntu**: `curl`, HTTPS certificates, Git, a C compiler (`cc`/`gcc`), a C++ compiler (`c++`/`g++`), libc headers and a linker (`binutils`, pulled in by GCC). In a terminal with sudo (or as root without `sudo`):

~~~bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends ca-certificates curl git gcc g++ libc6-dev
~~~

- **macOS**: install Xcode Command Line Tools (`xcode-select --install`), which provide Git, Clang/Clang++, headers and the SDK. Finish the installation dialog before continuing.
- **Windows x86_64**: install [Git for Windows](https://git-scm.com/downloads/win) and [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022) with **Desktop development with C++**, **MSVC C++ x64/x86 tools** and the **Windows SDK**. Keep existing installations if these components are already available.

The build was checked on Linux x86_64 with Rust 1.95.0. Other platforms have not been reverified.

Download the public tagged sources (Bash or PowerShell). `lm-resizer` keeps its state in `~/lm-resizer`, so clone from another directory (for example `mkdir -p ~/src && cd ~/src` in Bash, or `New-Item -ItemType Directory -Force "$HOME\src" | Set-Location` in PowerShell) rather than from your home folder:

~~~sh
git clone --branch v0.2.7 https://github.com/phuetz/lm-resizer.git
cd lm-resizer
~~~

Run the Rust blocks below from this checkout's root. If you already have a checkout, do not clone it a second time.

Linux/macOS (Bash):

~~~bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.95.0
. "$HOME/.cargo/env"
cargo --version
cargo install --quiet --path . --locked --root "$HOME/.local"
export PATH="$HOME/.local/bin:$PATH"
lm-resizer --version
~~~

Windows x86_64 (PowerShell):

~~~powershell
$rustupInstaller = Join-Path $env:TEMP 'rustup-init.exe'
Invoke-WebRequest -Uri 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile $rustupInstaller
& $rustupInstaller -y --no-modify-path --profile minimal --default-toolchain 1.95.0
$env:Path = "$(Join-Path $env:USERPROFILE '.cargo\bin');$env:Path"
cargo --version
$installRoot = Join-Path $env:USERPROFILE '.local'
cargo install --quiet --path . --locked --root "$installRoot"
$env:Path = "$installRoot\bin;$env:Path"
lm-resizer --version
~~~

If Rust is missing or too old, the rustup steps at the start of your platform block install the repository's selected toolchain. If rustup is already installed and its bin directory is on PATH, you can skip those steps. `--no-modify-path` leaves your profile files and permanent PATH intact; subsequent commands set PATH for the current terminal only. When distribution Rust is already installed, rustup may print `cannot install while Rust is installed`, followed by `continuing (because the -y flag is set and the error is ignorable)`. rustup reports the error as ignorable and continues because of `-y`: check the exit code and `cargo --version` after sourcing `.cargo/env`; it should report 1.95.0. The distribution Rust remains installed. [Official Rust installation instructions](https://www.rust-lang.org/tools/install/).

Cargo downloads dependencies into `~/.cargo` (`%USERPROFILE%\.cargo` on Windows) even when a build fails; rustup stores compilers in `.rustup`. These caches are separate from the `.local` install prefix. If Cargo is not 1.95.0 in this checkout, check PATH (`command -v cargo` in Bash, `Get-Command cargo` in PowerShell), `rustup show active-toolchain` and any `RUSTUP_TOOLCHAIN` override. Stop if `cargo install` fails: the examples and uninstall command below require a successfully installed binary. If `~/.local/bin/lm-resizer` already exists (for example after a prebuilt install), Cargo refuses with `binary lm-resizer already exists in destination`; remove that file or rerun with `--force`.

To remove a binary installed with Cargo:

~~~bash
cargo uninstall --root "$HOME/.local" lm-resizer
~~~

Windows (PowerShell):

~~~powershell
cargo uninstall --root "$installRoot" lm-resizer
~~~

## Uninstall

Undo what you installed, in this order.

1. Hooks, per project:

~~~bash
lm-resizer uninstall-hooks --client all --project-dir .
~~~

   This removes the guidance blocks, the generated helpers and the native hook files of the five clients (Codex, Claude, Gemini, Copilot, Cursor) when they are still exactly as generated, for the current binary or for the binary path written in the file; a hand-edited native hook file is left alone. Instruction files created by a current installation are removed if still empty after removing the block; pre-existing instruction content is restored.

2. MCP servers, with the same client and scope as `install`:

~~~bash
lm-resizer uninstall --client all --scope all --project-dir .
~~~

   `--scope all` covers the project and the global configurations (`project` or `global` alone also work). This removes only the `lm-resizer` entry from `.mcp.json` and `.cursor/mcp.json` (key `mcpServers`), from `.vscode/mcp.json` (key `servers`) and the `[mcp_servers.lm_resizer]` table of `~/.codex/config.toml` (Codex uses the global scope); other servers stay, and JSON files and `~/.codex/config.toml` remain even when empty because their origin is unknown. Codex global configuration is untouched by `--scope project`.

3. Recorded data. Raw-output archives, command history and the CCR database live in the state directory, printed as `state_directory` by `lm-resizer config`. It is `LM_RESIZER_STATE_DIR` when that variable is set; otherwise it is a `lm-resizer` subdirectory of the first variable set among `LOCALAPPDATA`, `XDG_STATE_HOME`, `HOME` and `USERPROFILE`: `~/lm-resizer` on Linux and macOS without `XDG_STATE_HOME`, `$XDG_STATE_HOME/lm-resizer` with it, `%LOCALAPPDATA%\lm-resizer` on Windows. Delete the archives, check the directory, then remove it:

~~~bash
lm-resizer tee purge --all
lm-resizer config
rm -rf "$HOME/lm-resizer"
~~~

The last line removes the default directory only. If `lm-resizer config` prints another `state_directory`, remove exactly that path, never its parent (`XDG_STATE_HOME` or `LOCALAPPDATA` hold other programs' data). If `LM_RESIZER_STORE` is set, the CCR database is that file: remove it too.

4. The binary: `cargo uninstall` as shown in "Install from source", or delete `~/.local/bin/lm-resizer`.

## When not to use it

- Do not treat a shortened view as a complete audit trail: inspect the saved original for security, compliance or subtle failures.
- Do not expect savings on every input. Short commands and text with little repetition may stay unchanged.
- Token reductions on command outputs do not guarantee proportional API invoice savings or benchmark task success: real-world agent costs also depend on multi-turn context caching and prompt structure. Neither agent tasks nor billing were tested here.

LM Resizer is Apache-2.0 licensed. [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

[Credits and inspiration licenses](THIRD-PARTY-NOTICES).

HuggingFace tokenizers are optional: build with `--features hf-tokenizer` to
load local tokenizer JSON or call `from_pretrained_verified(repo, commit, sha256)`.
Unpinned Hub downloads are rejected. The default build excludes tokenizers,
hf-hub and their maintenance advisories; the optional feature uses fancy-regex
and does not compile Oniguruma or C++ esaxx. SQLite and ring still compile C.
See THIRD-PARTY-NOTICES for optional dependency advisories and ONNX downloads.

Resource bound for token metrics: above 2 MiB, or with a non-whitespace span
longer than 64 KiB, BPE counting falls back to `bytes/4`, explicitly marked
`token_count_method: approximate`. These records are excluded from exact
historical token totals. Compression and original-byte retrieval remain available.

Adaptive diversity sizing clusters at most 512 uniformly sampled items on
large transcripts. Selection still covers all lines, and CCR retains the full
original. This bounds quadratic heuristic work without sampling the evidence store.
