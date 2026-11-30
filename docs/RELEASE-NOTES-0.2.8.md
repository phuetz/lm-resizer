# LM Resizer 0.2.8 — release preparation

This release carries the field-test fixes of 2026-11-23 (state directory,
release tooling and tests) and the publication-readiness corrections: a clippy
clean tree, a dependency lock without known vulnerabilities, and a version
aligned to 0.2.8. It has not been published by this preparation process.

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
- Version 0.2.8 is aligned across the Cargo manifests, the lock, the npm
  package, the plugin metadata, both installers and the release documentation.
- crates.io metadata is prepared: `documentation` for the CLI crate, a versioned
  `lm-resizer-core` path dependency, `publish = false` for the WASM crate
  (distributed through npm), and the workspace author.

## Validation and limitations

Validation is platform- and revision-specific. On 28 November 2026, on Linux
x86_64 with Rust 1.95.0, the following commands passed on the prepared tree:

- `cargo build --workspace --release --locked`: exit 0, 223 crates compiled.
- `cargo test --workspace --release --locked --no-fail-fast`: exit 0,
  89 test binaries, 1701 passed, 0 failed, 2 ignored.
- `cargo fmt --check`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
- `cargo audit`: exit 0, 0 vulnerability, 2 unmaintained warnings
  (`number_prefix`, `paste`) with no fixed upgrade available.
- `node scripts/check-release-version.cjs`: `Release versions aligned: 0.2.8`.

Not exercised here: native Windows, macOS, the static musl artifact, the Docker
matrix, a real signed installation, and the crates.io / npm publications. The
Linux results certify neither another platform nor a later tree.
Installer signature verification still requires the maintainer's release key and
signed release assets; an empty key fails with `RELEASE_KEY_NOT_CONFIGURED`.
The local source archive is **unsigned**. The local proxy does not authenticate
local clients; see [SECURITY](../SECURITY.md). No universal compression ratio or
provider billing savings are promised.
