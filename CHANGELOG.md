# Changelog

## [0.2.11] - 2026-12-21

New release signing key. See the
[0.2.11 release notes](docs/RELEASE-NOTES-0.2.11.md).

- Replace the public verification key in both installers. The passphrase of the
  earlier key was lost before it signed any release. That key did not leak.
- Add `--passphrase-file` to `scripts/sign-release.sh`. It refuses a file that
  other accounts can open, and the passphrase is never displayed.
- Stop the Windows release check from reading exception table addresses as text.
- Keep the source-only tags `v0.2.9` and `v0.2.10` untouched.

## [0.2.10] - 2026-12-21

Source-only public tag. No signed binaries were published for it. See the
[0.2.10 release notes](docs/RELEASE-NOTES-0.2.10.md).

### Version and release preparation

- Align workspace manifests, `Cargo.lock`, npm WASM metadata, plugin manifests,
  installer defaults, local package checks and prepared release documentation
  on `0.2.10` without rewriting `v0.2.9`.
- Keep signed download commands in `docs/RELEASE.md` until signed assets are
  published and verified on all target platforms.

### Windows changes after v0.2.9

- Preserve the existing PATH, handle an empty value, resolve relative install
  paths and check providers and separators before modifying the user PATH.
- Keep the installed version usable during updates. Handle concurrent
  replacement and bounded retries for locked executables.
- Preserve literal script arguments and support long local and UNC paths.
- Display UTF-16 diagnostics while keeping the original archive bytes.
  Protect unrelated files during state updates.
- Improve first-run help, recovery and removal guidance. Exercise MCP relay,
  live output, interruption and installation with the intended executable.

### Publication checks

- Inspect embedded text separately from machine instructions, verify live
  stderr alongside the JSON report and support read-only source checkouts.
- Remove internal records from the published fixtures. Validate the public
  key encoding and keep download commands in the release guide until signed
  assets are available.

## [0.2.9] - 2026-12-09

### Source tag

Both installers embed the same RSA-3072 public key and verify the checksum,
signature and binary version. No signed binaries are available for this tag.
See the [0.2.9 release notes](docs/RELEASE-NOTES-0.2.9.md).

## [0.2.8] - 2026-12-09

Field-test fixes of 2026-11-23 (state directory, release tooling and tests),
the publication-readiness corrections, and the recognition of execution
wrappers with the related statistics fixes below.

### State directory
- The default state directory is `~/.local/state/lm-resizer` on Linux and macOS
  (`%LOCALAPPDATA%\lm-resizer` on Windows and `$XDG_STATE_HOME/lm-resizer` are
  unchanged). The old default, `~/lm-resizer`, is the folder `git clone` creates
  from HOME: state was written into the clone, and the documented
  `rm -rf ~/lm-resizer` removed the clone. An existing `~/lm-resizer` that holds
  earlier state and is neither a Git checkout nor a source tree stays in use.
- Empty `LM_RESIZER_STATE_DIR`, `LM_RESIZER_STORE`, `LOCALAPPDATA`,
  `XDG_STATE_HOME` and `HOME` count as unset, and a relative `XDG_STATE_HOME` is
  ignored. An empty `LM_RESIZER_STATE_DIR` used to put the state in the current
  directory, even for `stats`.

### Release tooling and tests
- `check-release.sh`, `package-release.sh`, `smoke-proxy-preview.sh`,
  `build-wasm.sh` and `check-cli-reference.sh` read binaries from Cargo's target
  directory (`CARGO_TARGET_DIR` included) instead of a hard-coded `target/`, which
  let a stale binary be checked or packaged.
- The source-export privacy scan skips Python caches at any depth, so a second
  `check-release.sh` run on the same export no longer fails.
- The ripgrep test is skipped with a `[SKIP]` message when `rg` is not on `PATH`
  (common on Windows) instead of failing `cargo test --workspace`.
- `check-release.sh` now runs
  `cargo clippy --workspace --all-targets --locked -- -D warnings`; the gate no
  longer stays green while a clippy error remains in the tree.

### Dependencies
- `rusqlite` moves to 0.43 (`libsqlite3-sys` 0.40), which fixes
  RUSTSEC-2026-0459. `cargo update` refreshes the rest of the lock: rustls,
  rustls-webpki, webpki-roots, url, tokio, anyhow, rustix and crossbeam-epoch
  among others. `cargo audit` reports no vulnerability; the two unmaintained
  transitive crates (`number_prefix`, `paste`) have no fixed upgrade.
- `serde_json` moves to 1.0.157, which fixes RUSTSEC-2026-0649,
  RUSTSEC-2026-0650 and RUSTSEC-2026-0659. All three were reported on
  2026-12-06; 0649 and 0650 were published on 2026-12-07, and 0659 on
  2026-12-08.
  `serde`, `serde_core` and `serde_derive` move to 1.0.230 and
  `pin-project-lite` to 0.2.19, replacing versions yanked from crates.io.
- The minimum Rust version for `lm-resizer-core` and `lm-resizer-wasm` rises
  from 1.86 to **1.89**. The RUSTSEC-2026-0459 fix forces it: `rusqlite` 0.43
  requires 1.89, `libsqlite3-sys` 0.40 and `encoding_rs` 0.8.44 require 1.88.
  The workspace `rust-version`, the CI `minimum-rust` matrix, both crate
  READMEs and the documentation are aligned; the CLI keeps its 1.91 minimum.

### Publication metadata
- Version 0.2.8 is aligned across the Cargo manifests, the npm package, the
  plugin metadata, both installers and the release documentation.
- crates.io metadata is prepared: `documentation` for the CLI crate, a
  versioned `lm-resizer-core` path dependency, and `publish = false` for the
  WASM crate (distributed through npm). The workspace author is set.

Publication, signing and platform limitations: [release notes](docs/RELEASE-NOTES-0.2.8.md).

### Execution wrappers and statistics
- Recognize POSIX/Linux execution wrappers (`env`, `nice`, `ionice`, `timeout`,
  `stdbuf`, `nohup`, `setsid`, `chrt`, `taskset`) and chained combinations via a
  single conservative unwrapper shared by filter routing, test-runner detection,
  interactive/live-output guards, `rewrite`, `rewrite-shell`, the `PreToolUse`
  hook and statistics aggregation. `rewrite`, `rewrite-shell` and the hook
  decline unknown options or unreadable forms such as `env -S`. An explicit
  `exec` cannot identify the inner command in these cases, but may still apply
  a lossless codec to an entire structured output, such as JSON compaction.
  Output-adding wrappers (`time`, `strace`, `ltrace`,
  `valgrind`, `perf`, `script`) are explicitly excluded so their output remains
  verbatim. Wrapper diagnostic lines (such as `timeout -v` expiry messages) and
  exit codes (e.g. `124`) are preserved by a wrapper-line guard.
- **Conservative behavior on `setsid`, wrapped `git log`, and wrapped test
  runners**:
  - `setsid` without `-w`/`--wait` (including `setsid -c`, `setsid -f`, or
    chained behind `nice`) is left untouched by `rewrite`, `rewrite-shell` and
    `PreToolUse` hooks so detached non-TTY execution does not turn a child
    failure into exit code `0`; `setsid -w`/`--wait` waits for the child and is
    rewritten normally.
  - Wrapped `git log` commands are intentionally not compacted (unwrapping
    routes with `executed = false` to preserve the closed allowlist of
    `git_log_compact_allowed`).
  - Wrapped test runners (e.g. `nice -n 10 python3 -m pytest`,
    `env A=1 nice -n 10 timeout 600 cargo test`) are now routed to
    `lossless:test-output` and named by their inner command in `by_command`,
    while their output remains verbatim/unreduced (0 bytes saved, as for
    unwrapped test runners).
- **Statistics `by_command` key change**: `stats --json` (`summarize_history`)
  recomputes `by_command` on read from the full command line stored in
  `exec-history.jsonl`, so wrapped commands—including older `exec-history.jsonl`
  entries written by previous versions—are reclassified under the inner command
  when it can be identified (e.g. `find src`, `cargo test`, `python3 -m` instead
  of `nice -n` or `env FOO=1`). Previously exported stats/snapshots keep their old
  keys, while `exec-history.jsonl` continues to record the full command line.
  Entries without `command_argv`, including older entries and new non-Git
  entries, are split on whitespace, so arguments containing spaces can be
  grouped incorrectly: `env QA=two words nice -n 10 git status` can become
  `words nice` rather than `git status`. New Git entries whose subcommand is
  identified retain argument boundaries.

### Fixes and compatibility notes
- Explicit `exec` without a terminal adds `-w` to recognized `setsid` wrappers
  when capture creates a process group. A forked child is awaited and its exit
  status is returned.
- Successful `tee read` calls contribute to the `tee` source in retrieval
  statistics, using the archive ID and the number of bytes delivered by a
  full read, a line range, or a regex selection with context.
- Execution statistics report signed byte and token savings, including in
  `by_filter` and `by_command`, so larger views show measurable expansion.
- `stats` groups Git commands by subcommand after skipping global options
  such as `--no-pager`, `-C`, `-c`, and `--git-dir`. New Git history entries
  preserve argument boundaries, including paths and values with spaces.
- Recognized test runners preserve complete traces through
  `lossless:test-output`, including diagnostics about Git identity.
- `exec` prints a `[tee:…]` hint on stderr when it compacts JSON, keeping the
  hint out of the JSON on stdout. Verbatim captures remain available through
  `tee list` and `exec --json` without a visible recovery hint.
- `tee list` shows captures newest first by modification time, with file
  names breaking ties.
- `rewrite` guards against self-wrapping by reporting `supported: false`
  for `lm-resizer` invocations.

## [0.2.7] - 2026-11-16 (prepared 2026-11-06)

### Output and recovery
- Recognized test runners return their complete output on success and failure
  (`lossless:test-output`) across CLI, pipe, captured-output and MCP interfaces.
  Explicit `summary`, `test` and `err` views remain available on request.
- Compact JSON tables validate their decoded data before use. Duplicate keys and
  number spellings that cannot round-trip use a text-preserving fallback.
  File-reading commands retain their exact text, including JSON files.
- Short failures keep their raw body. `--raw-on-failure` adds no status header;
  JSON metadata and the process exit code carry the failure status. Separate
  streams describe their ordering, and live output is not printed twice.
- Consecutive journalctl short-format records are grouped only when host, unit,
  PID and message match; first/last timestamps and diagnostics stay visible.
- Explicit views mark omissions and expose recovery. Non-UTF-8 bytes remain
  recoverable. Missing tee and expired CCR references explain the next action;
  `tee list` sorts archives by descending UTC modification time.
- Execution, MCP and HTTP statistics share activity semantics. Exact token counts
  are separated from declared estimates; net savings include output growth.

### Security and configuration
- The local HTTP proxy rejects foreign browser origins and upstream redirects,
  bounds response reads and confines upstream paths to the configured prefix.
  User prompts and tool arguments are preserved during proxy transformations.
- Configuration, trust registries, histories, CCR and shared stores reject unsafe
  symbolic links. Private configuration writes are atomic and preserve TOML
  comments and multiline values. Learning reports omit historical command text.
- Installers require an archive signature verified with the embedded maintainer
  key before extraction or execution, in addition to SHA-256 and version checks.
  An absent key produces `RELEASE_KEY_NOT_CONFIGURED`.
- HuggingFace tokenizers are optional. Hub downloads require a pinned repository,
  commit and SHA-256; default builds omit that dependency surface.
- Native and WASM entry points check lengths and allocation failures. Image
  parsing rejects corrupt PNG and truncated JPEG/GIF data.

### Installation and portability
- Project-scoped MCP installation/removal preserves global configuration and
  pre-existing files. Hook removal preserves edited native files and removes
  only generated instruction files that are empty after cleanup.
- Hooks leave recognized tests and interactive or long-running commands alone.
  Permission rules must cover the rewritten command when a hook is enabled.
- Windows trust registries can be rewritten; the UTF-8 recovery test uses a
  native PowerShell producer when a Unix shell is unavailable.
- CLI source installation requires Rust 1.91; core and WASM require 1.86.
  The repository pins Rust 1.95.0. Offline Python verification and packaging
  scripts are development tools, not runtime dependencies.
- Release checks replay the Windows byte contract, including short and long raw
  failures. Public documentation distinguishes candidate validation from signed
  installation. Prepared installer commands remain in the release checklist
  until signed artifacts are published.
- Cargo package metadata and package contents are explicit. Public documentation
  withdraws the obsolete comparison and links to bundled, reproducible examples.

Publication, signing and platform limitations: [release notes](docs/RELEASE-NOTES-0.2.7.md)
and [publication gates (FR)](docs/PUBLICATION.md).

## [0.2.6] - 2026-10-12

- Successful test runners return their entire output; 0.2.7 extends this rule
  to failed runs. Explicit diagnostic views preserve the producer's exit code.
- Raw archives reject symbolic links, hard links and special files. Existing
  private archives are compared byte for byte before reuse. State files with
  overly broad permissions are tightened on the checked descriptor.
- Agent hooks preserve argument vectors, normalize client names and avoid
  interactive commands. Installation is idempotent and custom files are kept.
- `smart --ast` summarizes source structure locally. Search, compiler and test
  diagnostics retain locations and values; Git history handling preserves commits.
- Release builds remap builder paths. The public CLI reference and Windows
  recovery instructions accompany binary archives.
- Invalid executables on macOS are rejected without a fallback to a shell.
- The Windows installer waits for version checks and retries cleanup of locked
  files, reporting any path it cannot remove.

## [0.2.5] - 2026-10-08

- Included the 0.2.4 changes, which were not released separately.

## [0.2.4] - never released separately; included in 0.2.5

- Aligned Cargo, npm, WASM, plugin and installer versions.
- Corrected source-install prerequisites and platform-specific shell examples.
- Added CCR retrieval to native and JavaScript interfaces and bounded stores.
- Preserved stdin, empty shell arguments, UTF-8 diagnostics and failure status.
- Added explicit token accounting and documented state-directory cleanup.

## [0.2.3]

- Added binary installers and SHA-256 verification for Linux, macOS and Windows.
  Signature enforcement was added in 0.2.7.

## [0.2.2] - 2026-09-16

- Added an optional agent skill and an idempotent skill installer with backup
  and custom-file preservation.

## [0.2.1]

- Earlier development version.
