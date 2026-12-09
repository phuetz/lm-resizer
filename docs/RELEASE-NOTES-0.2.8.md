# LM Resizer 0.2.8 — release preparation

This release carries the field-test fixes of 2026-11-23 (state directory,
release tooling and tests), the publication-readiness corrections (a clippy
clean tree, a dependency lock without known vulnerabilities, and a version
aligned to 0.2.8), and the recognition of execution wrappers such as `nice`,
`env` and `timeout`, with the related statistics fixes. It has not been published by this preparation process.

## Changes

- The default state directory is `~/.local/state/lm-resizer` on Linux and macOS
  (`%LOCALAPPDATA%\lm-resizer` and `$XDG_STATE_HOME/lm-resizer` are unchanged).
  State is no longer written into a `~/lm-resizer` clone. Empty environment
  variables count as unset and a relative `XDG_STATE_HOME` is ignored.
- Release scripts read binaries from Cargo's target directory
  (`CARGO_TARGET_DIR` included), the source-export privacy scan skips Python
  caches at any depth, and the ripgrep test is skipped with `[SKIP]` when `rg`
  is absent.
- JSON column views keep `-0` as its exact lexeme and still refuse a view when
  another numeric lexeme (`1e3`, `1E+3`, `4.0E-0`, …) would be rewritten.
- `check-release.sh` and `check-release.ps1` now run
  `cargo clippy --workspace --all-targets --locked -- -D warnings`, so the
  aggregate gate cannot stay green while a clippy error remains.
- `rusqlite` moves to 0.43 (`libsqlite3-sys` 0.40, bundled SQLite 3.54) and the
  lock is refreshed: rustls 0.23.46, rustls-webpki 0.103.17, webpki-roots
  1.0.12, url 2.5.9, tokio 1.54.1, anyhow 1.0.105, rustix 1.1.6 and
  crossbeam-epoch 0.9.21 among others.
- The minimum Rust version for `lm-resizer-core` and `lm-resizer-wasm` rises
  from 1.86 to 1.89, forced by the RUSTSEC-2026-0459 fix (`rusqlite` 0.43 needs
  1.89; `libsqlite3-sys` 0.40 and `encoding_rs` 0.8.44 need 1.88). The CLI
  keeps its 1.91 minimum.
- `serde_json` moves to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659, reported on 2026-12-06; the first two were published on
  2026-12-07 and the third on 2026-12-08); `serde` 1.0.230 and
  `pin-project-lite` 0.2.19 replace yanked versions.
- POSIX/Linux execution wrappers (`env`, `nice`, `ionice`, `timeout`,
  `stdbuf`, `nohup`, `setsid`, `chrt`, `taskset`) are recognized by filter
  routing, test-runner detection, `rewrite`, `rewrite-shell`, the
  `PreToolUse` hook and statistics. Automatic rewriting declines unreadable
  forms such as `env -S`; explicit `exec` may still apply a lossless codec to
  the entire structured output (for example JSON compaction). Wrappers that
  add output (`time`, `strace`, `valgrind`, …) are excluded.
  `setsid` without `--wait` is not automatically rewritten. Wrapped `git log`
  may be rewritten, but its output is not compacted.
- `stats --json` reclassifies wrapped commands on read under their inner
  command when it can be identified, including for older history entries, and
  reports signed byte and token savings. Git commands are grouped by subcommand
  after global options. Entries without `command_argv`, including older entries
  and new non-Git entries, are split on whitespace and can be misclassified when
  an argument contains spaces. For example,
  `env QA=two words nice -n 10 git status` can be grouped as `words nice`. New
  Git entries whose subcommand is identified keep argument boundaries.
- `exec` prints its `[tee:…]` hint on stderr when it compacts JSON, `tee list`
  shows newest captures first, and `rewrite` refuses to wrap `lm-resizer`
  itself.
- Version 0.2.8 is aligned across the Cargo manifests, the lock, the npm
  package, the plugin metadata, both installers and the release documentation.
- crates.io metadata is prepared: `documentation` for the CLI crate, a versioned
  `lm-resizer-core` path dependency, `publish = false` for the WASM crate
  (distributed through npm), and the workspace author.

## Validation and limitations

Validation is platform- and revision-specific. On 9 December 2026, an archive
of revision `a8c478a02` was checked on Linux x86_64 with Rust 1.95.0. The
subsequent change records these validation results:

- `nice -n 10 node scripts/build-release-artifact.cjs native`: exit 0; this
  runs the native `cargo build --release --locked` with remapped paths.
- `nice -n 10 cargo test --workspace --release --locked --offline --no-fail-fast -- --test-threads=4`:
  exit 0, 101 result blocks, 1,796 passed, 0 failed, 2 ignored. Loopback was
  excluded from the proxy and npm ran offline.
- `nice -n 10 cargo fmt --check`: exit 0.
- `nice -n 10 cargo clippy --workspace --all-targets --locked -- -D warnings`:
  exit 0.
- `nice -n 10 cargo audit --no-fetch`: exit 0 against the local advisory
  database (1,629 advisories, 393 dependencies), 0 vulnerabilities and 2
  unmaintained warnings (`number_prefix`, `paste`) with no fixed upgrade.
- `nice -n 10 node scripts/check-release-version.cjs`: exit 0,
  `Release versions aligned: 0.2.8`.
- `nice -n 10 sh scripts/check-release.sh`: exit 0, including the release
  tests, native and WASM package checks, and offline npm publication dry-run.

The installed `cargo fmt` and `cargo audit` reject `--locked`; the Node check
has no such option. The `Cargo.lock` SHA-256 remained
`e98c826beb0ea64d6897d69bc829dc4c1ce6376915e41709688a0a00ffb1022d`
through the checks. The CLI minimum (Rust 1.91) and the crate minimum (1.89)
were not checked with those toolchains here.
Not exercised here: native Windows, macOS, the static musl artifact, the Docker
matrix, a real signed installation, and the crates.io / npm publications. The
Linux results certify neither another platform nor a later tree.
Installer signature verification still requires the maintainer's release key and
signed release assets; an empty key fails with `RELEASE_KEY_NOT_CONFIGURED`.
The local source archive is **unsigned**. The local proxy does not authenticate
local clients; see [SECURITY](../SECURITY.md). No universal compression ratio or
provider billing savings are promised.
