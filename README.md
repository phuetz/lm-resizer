# LM Resizer

![LM Resizer — protect the context window, keep the useful signal](docs/infographic-lm-resizer.webp)

**Shorten noisy command output before it reaches your coding agent — and never lose a failure.** LM Resizer is a fast, local Rust CLI for developers who drive tests, builds, Git, containers and other tools through an AI coding agent such as Claude Code, Codex, Cursor, Gemini CLI, an MCP client or a custom pipeline. It runs a command, keeps a compact result for the agent, and stores the original for instant recall: the bytes and the order of each stream are exact, while the order between stdout and stderr is guaranteed only in the default mode (see [Recover the exact output](#recover-the-exact-output)).

On a benchmark of 61 command captures it saves a mean of **20.81%** of tokens (median **0.00%**) with the raw recovery included, keeps the producer's exit code in **61/61** cases and starts in about **5 ms** (`lm-resizer --version`; an `exec` run also launches the wrapped command and takes about **20 ms**). On a second corpus of 10 JSON and mixed outputs it saves **37.42%** and keeps all 38 checked facts (benchmark with Headroom 0.41 (not included in this public export)). Zero telemetry, 100% local, deterministic.

![Example of LM Resizer processing command output](docs/lm-resizer-hero.png)

[Français](README.fr.md) · [Comparison benchmark](bench/native/README.md)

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

## See it work

`tool-output` processes output that a host already captured (`exec` runs the command and applies the same view). A JSON array of objects becomes a table, and the exact original stays one command away. From a clone of this repository, replay this bundled capture, the last eight tags of `serde-rs/json` from the public GitHub API (3731 bytes):

~~~console
$ lm-resizer tool-output --command 'curl -s https://api.github.com/repos/serde-rs/json/tags?per_page=8' --input fixtures/json-real/github-tags.json
[lm-resizer compact JSON v1: same data as the JSON output (3731 bytes), not its bytes; exact original: lm-resizer tee read e66f04e5ad57. Tables: each row gives the "# rows" cells, then key=value where it differs from "# default"; ~ = key absent. a.b = key b inside object a. "# prefix" columns omit that prefix.]
# columns: name zipball_url tarball_url commit.sha commit.url node_id
# objects: commit
# prefix: zipball_url=https://api.github.com/repos/serde-rs/json/zipball/refs/tags/ tarball_url=https://api.github.com/repos/serde-rs/json/tarball/refs/tags/ commit.url=https://api.github.com/repos/serde-rs/json/commits/
# rows: name zipball_url tarball_url commit.sha commit.url node_id
v1.0.154 v1.0.154 v1.0.154 20572a6d066958542d79cdd6cf1a7cd9f0c8e1f8 20572a6d066958542d79cdd6cf1a7cd9f0c8e1f8 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTU0
v1.0.153 v1.0.153 v1.0.153 4b2d7264cef72ef297058ef7d731e7d77574cf3e 4b2d7264cef72ef297058ef7d731e7d77574cf3e MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUz
v1.0.152 v1.0.152 v1.0.152 c9f1e3b0216328591262889d9a1c2771f3dd5fff c9f1e3b0216328591262889d9a1c2771f3dd5fff MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUy
v1.0.151 v1.0.151 v1.0.151 de8500740cdcabffb9734f503e4889def823cf10 de8500740cdcabffb9734f503e4889def823cf10 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUx
v1.0.150 v1.0.150 v1.0.150 a1ae73ac6a6940a4a57c673aebaa13ed4dfe3e8c a1ae73ac6a6940a4a57c673aebaa13ed4dfe3e8c MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUw
v1.0.149 v1.0.149 v1.0.149 4f6dbfac79647d032b0997b5ab73022340c6dab7 4f6dbfac79647d032b0997b5ab73022340c6dab7 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTQ5
v1.0.148 v1.0.148 v1.0.148 8b291c4c5620476d6834c69fbfb24d13a24d4596 8b291c4c5620476d6834c69fbfb24d13a24d4596 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTQ4
v1.0.147 v1.0.147 v1.0.147 62d6e8d6158ccc1608fb57d9a8a73cc8d15f5b2a 62d6e8d6158ccc1608fb57d9a8a73cc8d15f5b2a MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTQ3
~~~

The JSON reports **1585** original tokens and **967** in the view, header included. The view holds the same data, not the same bytes: `lm-resizer tee read e66f04e5ad57` returns the original byte for byte (`lm-resizer tee read e66f04e5ad57 | cmp - fixtures/json-real/github-tags.json` prints nothing).

Test runners are the opposite case. Since 0.2.7 they come back raw, on success and on failure, because a test can print anything (a relayed `git log`, a security warning) that a summary would hide. Bundled captures, replayed with the 0.2.7 binary and `o200k_base`:

| Capture | `--command`, `--exit-code` | Original | Output | Why |
|---|---|---:|---:|---|
| `fixtures/json-real/github-tags.json` | `curl -s https://api.github.com/repos/serde-rs/json/tags?per_page=8`, `0` | 1585 | 967 | JSON table, original in tee |
| `fixtures/json-real/cargo-metadata.json` | `cargo metadata --format-version 1 --no-deps`, `0` | 9075 | 3322 | JSON table, original in tee |
| `bench/corpus/cargo_fail.txt` | `cargo test`, `101` | 792 | 792 | test runner: raw, even when it fails |
| `bench/corpus/cargo_ok.txt` | `cargo test`, `0` | 837 | 837 | test runner: raw |
| `bench/corpus/pytest_ok.txt` | `pytest`, `0` | 937 | 937 | test runner: raw |
| `bench/corpus/git_log.txt` | `git log`, `0` | 2320 | 2320 | `git log` is shortened only by `exec` in a simple direct call |

Reproduce any row with `lm-resizer tool-output --command '<command>' --exit-code <code> --input <file> --json`: the JSON reports `original_tokens`, `compressed_tokens` and `tokens_saved` with `token_count_method: "exact"`. `--exit-code N` declares the producer's actual status; the text is never used to guess it. `tests/readme_example.rs` replays the example and every row of this table.

## Why LM Resizer? (compared with a reference CLI filter and Headroom)

Two other tools are commonly used to shrink command output: a command-output filter (the pinned reference, named in [the benchmark](bench/native/README.md)) and Headroom. Their own published numbers are reproduced in [`bench/native/windows-release/delivery.md`](bench/native/windows-release/delivery.md) on the same 61 captures, tokenized with `o200k_base`, raw recovery included:

| 61 command captures, `o200k_base` | LM Resizer 0.2.7 | Reference CLI filter, pinned | Headroom 0.39.1, general API |
|---|---:|---:|---:|
| Median tokens saved, raw recovery included | 0.00% | 15.81% | 0.00% |
| Mean tokens saved, raw recovery included | 20.81% | 32.61% | 1.91% |
| Producer exit code preserved | 61/61 | 52/61 | not measured |
| Byte-exact raw recoverable | 61/61 | partial or none | no |

LM Resizer’s median (0%) and mean (20.81%) are below the reference’s 15.81% / 32.61%. `git log` is shortened only in a simple direct call with a proven default format; scripts, wrappers, Git captures and test runners remain raw. All 61 originals and exit codes are preserved; 34/61 views equal the reference. Keeping test output raw lowers the previous figures (4.87% / 27.61%). **The default replay floors now follow the requested 0.2.7 policy: 0.00% / 23.09%. The measured 20.81% mean remains below that floor, so the replay still exits 1.** See the [measurements and limits](bench/native/test-output-raw-20261015.md). The now-unavailable replay script produced these figures: replayed on 19 October 2026 with the 0.2.7 binary, it gives the same median, mean, 34/61 equal views and 61/61 recoveries and exit codes as on 15 October, and exited 1 on the former 4.87% / 27.60% floors. The 30 October replay, including the mixed-search diagnostic fix, still gives 0.00% / 20.81% and exits 1 against the current 0.00% / 23.09% floors. The Headroom column (0.39.1) was not replayed for 0.2.7.

### JSON and mixed outputs: the 19 October benchmark with Headroom 0.41

A second, smaller corpus measures the JSON view: 10 frozen cases, 47477 `o200k_base` tokens and 38 facts ("markers", such as an identifier, a time or an error code) that must still be in the output. Seven cases are synthetic (two JSON API responses, `rg --json`, container logs, a vitest failure, a build failure, a CSV file, a short prose file); three are real outputs from another project (dependencies, `git log`, `rg`). Headroom 0.41.0 (`headroom-ai`, versions pinned in `python-lock.txt`) is only executed, in two modes. This is a different Headroom version (0.41.0, here) from the 61-capture table above (0.39.1). Replayed on 19 October 2026 with the 0.2.7 binary (results not included in this public export):

| 10 cases, 47477 tokens | Output tokens | Saved | Markers kept |
|---|---:|---:|---:|
| LM Resizer 0.2.7 (`tool-output`) | 29709 | 37.42% | 38/38 |
| Headroom 0.41.0, agent mode | 32685 | 31.16% | 38/38 |
| Headroom 0.41.0, history mode without ML | 21545 | 54.62% | 36/38 |

| Case | Original | LM Resizer | Headroom agent | Headroom history |
|---|---:|---:|---:|---:|
| `json-jobs` (API response) | 12735 | 1340 | 3662 | 4111 |
| `json-search` (`rg --json`) | 8105 | 1912 | 2386 | 3619 |
| `logs-incident` (`docker logs`) | 12626 | 12626 | 12626 | 184, 2 markers lost |
| `vitest-failure` | 3790 | 3790 | 3790 | 3790 |
| `build-failure` (`npm run build`, exit 2) | 3545 | 3557 | 3545 | 3545 |
| `csv-quotas` | 3517 | 3517 | 3517 | 3517 |
| `dense-prose` | 39 | 39 | 39 | 39 |
| `real-deps` | 704 | 612 | 704 | 612 |
| `real-git-history` | 998 | 998 | 998 | 998 |
| `real-structural-search` (`rg -n`) | 1418 | 1318 | 1418 | 1130 |

All of LM Resizer's lead comes from the two JSON cases, whose views are reversible: `tee read` returned both originals byte for byte (`tee-recovery.json`). It saves nothing on five cases (logs, test failure, CSV, prose, `git log`): the output comes back unchanged. On `build-failure` it costs 12 tokens more than the original, the `[FAIL] Command failed (exit code: 2)` header. Headroom's history mode compresses more overall (54.62%) and more on `real-structural-search` (1130 tokens against 1318), but it turns the 12626 tokens of logs into 184 and loses 2 of the 38 markers there (`14:43 UTC`, `B-615`). These results hold for this corpus only.

The original benchmark corpora and replay scripts are not included in this public export; the historical results above cannot be replayed from this tree.

## Try it on your project

`exec` runs a command, gives the agent the shortened view and keeps the original. The examples below assume the wrapped tools are present: `git` and a current directory inside a Git repository (outside one, Git itself fails with exit 128 and there is nothing to shorten), and a Rust project with Cargo for `cargo metadata`. If a wrapped command is not installed, `exec` says `cannot execute <name>: command not found` and exits 127.

Check the install works anywhere, with no repository needed:

On Windows, use `lm-resizer exec -- cmd.exe /d /c echo hello` for the first example.

~~~bash
lm-resizer --version
lm-resizer exec -- echo hello
lm-resizer tee list
~~~

On Windows `echo` is a built-in of `cmd` and PowerShell, not a program, so `exec` cannot launch it: use `lm-resizer exec -- cmd /c echo hello`.

Then, from a Git repository and from a Rust project:

~~~bash
lm-resizer exec -- git log -100
lm-resizer exec -- cargo metadata --format-version 1 --no-deps
lm-resizer gain --history --project
~~~

`gain` can start negative: on a tiny output the view and the recovery line cost more tokens than the original. Real outputs turn the total positive. `git log` keeps each commit's header, author, date, title and three body lines: a history of short messages has nothing to shorten and is returned unchanged (0 tokens saved).

For any producer, `lm-resizer err|test|summary -- <command>` keeps diagnostics or test totals with adjacent context and a failure status header. `exec` and `tool-output` apply a dedicated view where one exists; any other program, script, wrapper, shell line or recipe runner is returned raw, and the summary applies only on request (`summary`). Every output remains recoverable with `tee read`. `gain` shows measured command and token totals; `gain --json` returns the full counters. See the [CLI reference](docs/CLI-REFERENCE.md).

For scripts, use `lm-resizer gain --json`.

`exec` preserves the producer's status (128 + signal on Unix). With `--stream` or `--raw-on-failure`, stdout and stderr are captured separately. Before filtering, the text contains stdout, then a `[stderr]` boundary, then stderr. Some views, including search views, remove that boundary, so the final view does not always identify each line’s stream. When both streams are present, a final annotation says that the displayed order is not chronological. JSON `streams` reports their byte counts; its `layout` describes the text before filtering, not necessarily the final view.

For the local HTTP proxy, `serve` and `wrap`, see the [CLI reference](docs/CLI-REFERENCE.md#local-http-proxy).

## The diagnostic guarantee

Recognised test runners return their raw body (`lossless:test-output`), regardless of status, flags or content. Blank lines, direct child output and text resembling a summary remain intact. A nonzero status may add a `[FAIL]` header without changing the body. Summarisation remains available on explicit request with `lm-resizer summary -- <command>`. Other views can omit lines: recover the original with `tee read`; see the [limits](docs/KNOWN-MISSES.md) and [CLI reference](docs/CLI-REFERENCE.md).

`git show HEAD | lm-resizer tool-output --command 'git show HEAD' > view.txt` then `lm-resizer expand -i view.txt` reconstructs reversible views, including `Patch v1` and `Patch v2` histories and diffs: shared file headers and identical runs are factored without dropping source or context lines.

## Recover the exact output

`exec` drains output through EOF, without a 10 MiB ceiling. The tee contains the producer bytes only: it never includes the view's `[stderr]` boundary or capture annotation. By default `exec` drains one shared pipe, so the tee keeps the producer's write order. In separate-stream modes (`--stream`, `--raw-on-failure`), each stream's bytes are exact and in order, but chunks are archived in drain order: the order between stdout and stderr is not guaranteed, and a chunk of one stream can fall inside a long line of the other. For an archived non-UTF-8 capture, `err`, `test`, `summary` and `observe` display `[tee:<id>]`. `exec` applies a final non-growth check: it omits that visible reminder when the modified view would be at least as large in bytes as the displayed original. The `[non-UTF-8 capture: … exact bytes in tee]` notice stays visible, and the identifier remains in the JSON `tee_hint` field and `tee list`. An `err`, `test` or `summary` view that omits lines also displays the reminder; another text view displays it when sufficiently reduced. Read the exact bytes with `lm-resizer tee read <id>`.

`tee list` shows modification dates in UTC and orders archives from newest to oldest. Archives are content-addressed, so a reused archive's date is its file modification date, not necessarily the time of the latest command. Take the identifier from the view, `tee_hint`, or the list, then read it:

~~~bash
lm-resizer tee list
lm-resizer tee read 5891b5b522d5
~~~

`lm-resizer --version` reports `lm-resizer 0.2.7`. JSON recovery metadata uses a marker such as `[raw: 5891b5b522d5]`; the archives have a `.log` extension.

## Agent integrations

The CLI also offers `compress` for files or standard input and `tool-output` for already captured command output, plus opt-in MCP, HTTP and agent hook integrations. `install --client all --scope project` configures project clients and leaves the global Codex configuration untouched. See [the agent integration guide](docs/CLAUDE_CODEX.md), [the release guide](docs/RELEASE.md) and [additional agent hooks](docs/AGENT_HOOKS.md) for those workflows. Every option, command and variable shown by `--help` is listed in [the CLI reference](docs/CLI-REFERENCE.md).

Copyable examples from this checkout (Bash):

~~~bash
printf 'hello world\n' | lm-resizer compress
lm-resizer exec -- git log -20
~~~

`compress` reads text from stdin; `tool-output` filters already captured output. Its `--command` argument describes the command and does not execute it. Small output may stay unchanged.

To configure Claude Code, Cursor and VS Code from your project root:

~~~bash
lm-resizer install --client all --scope project
~~~

This writes project files; Codex configuration is global and is not changed by this project-scoped command. Gemini CLI is not covered by `install`: use `lm-resizer init --client gemini --project-dir .` ([agent hooks guide](docs/AGENT_HOOKS.md)).

MCP exposes tools to a compatible client. Use `install-hooks` for guidance in AGENTS.md or CLAUDE.md and helper scripts; it relies on the agent following those instructions. Use `init-native-hooks` for supported clients that run native hooks automatically. Both hook approaches are optional.

### Hooks and permissions

Native agent hooks (`lm-resizer init-native-hooks`) can rewrite a supported Bash command into `lm-resizer exec -- <command>`; `install-hooks` supplies instructions and helpers for the agent to use. For Claude Code the hook only rewrites: it does not grant permission, so Claude Code asks for approval of the rewritten command like any other (checked on Claude Code 2.1.294). Only Codex requires the hook to answer `permissionDecision: allow`. For Cursor the hook answers `permission: "ask"`, never `allow`; Cursor documents `ask` as not enforced for `preToolUse`, so its effect there is unverified. The rewritten command no longer matches a permission rule written for the original: **a `deny` rule such as `Bash(cargo build)` does not stop `lm-resizer exec -- cargo build`**. Add a deny rule for the wrapped form too, for example `Bash(*exec -- cargo build*)`, or do not install the hook. Only a command that a view really reduces is rewritten, and never one that can prompt or never end (`git push|pull|fetch`, `git credential`, `npm test`, `npm run server`, `make run-server`, `docker run`, `docker compose exec -T`, `ssh`, `sudo`, Terraform without `-input=false`…): `exec` would hold its prompt or its log until it exits ([list](docs/KNOWN-MISSES.md)). See [SECURITY.md](SECURITY.md).

The hook rewrites a command only when it is one simple command. With `cd <dir> && …`, a pipe such as `| tail`, a redirection or `&&`, it leaves the line raw: nothing is shortened and nothing breaks. Agents often write `cd <dir> && cargo test 2>&1 | tail`; to benefit from the hook, have them run a supported command such as bare `cargo build` from the project directory.

## Reproducible token statistics

CCR (Compress-Cache-Retrieve) stores recoverable content by key; its default lifetime is 30 minutes. `bytes_saved` is signed: it sums `original_bytes - compressed_bytes` for records with both counts, including expansions. `net_bytes_saved` reports the same net total.

`lm-resizer stats --markdown` reports exact text token counts using the existing **tiktoken-rs / o200k_base** tokenizer (GPT-4o family). `exec`, `tool-output` and `compress` JSON expose `original_tokens`, `compressed_tokens`, signed `tokens_saved`, `tokenizer` and `token_count_method: "exact"`. Counts include the final recovery markers; a negative saving means the output uses more tokens. This reference encoding is not a claim about Claude, Llama or provider billing.

New execution history records persist both counts. Stats keep existing byte counters and JSON fields, and add measured token totals and `measured_commands` / `unmeasured_commands`. Old records lack the text needed for recounting: their `estimated_tokens_saved` remains an explicitly labelled historical estimate, separate from measured totals. `discover`, `discover-sessions`, `eval` and `learn` tokenize available original and filtered text; these are prospective filter savings. For JSON compatibility, `estimated_tokens_saved` in discovery/evaluation is an alias of the exact prospective `tokens_saved`, not a byte estimate.

[Counting method, compatibility and reproduction](docs/TOKEN-STATISTICS.md). The parity benchmark above uses `o200k_base`.

## Native filters and current measurements

The product uses its own Rust and TOML filters. Explicit inspection commands include `err`, `test`, `summary`, `json`, `deps`, `env`, `format`, `outline` and `dedup`. File reads remain literal. For a program without a native view only a whole JSON document (re-encoded as a table or compacted) and runs of at least twenty lines all prefixed with a log level are folded; other output from an unknown program and recipe runners keeps its raw body. A nonzero code may add a `[FAIL]` header, and a tee reminder may follow the output. Syntax outlines and exact repeated-message folding are opt-in.

**Mean saving including tee: 20.81%.** Median saving is 0.00%; all 61 raw recoveries and producer exit codes pass, and startup measures about 5 ms for `lm-resizer --version` and about 20 ms for `lm-resizer exec -- echo hello` (median of 60 runs, Linux, release build, loaded machine). These corpus medians are not a claim about arbitrary live repositories. [Current measurements, exact differences and limitations](bench/native/windows-release/delivery.md).

`env` masks names containing `PASSPHRASE` (including `PASSPHRASE_FILE`) and a `PASS` name component. This deliberately also masks benign names such as `PASS_COUNT`; filtering is conservative, based on names and credential URL shapes.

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
