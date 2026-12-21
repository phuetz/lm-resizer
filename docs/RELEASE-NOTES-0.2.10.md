# LM Resizer 0.2.10 — prepared release (untagged)

`0.2.10` is prepared in the repository manifests and installer defaults. The
public tag `v0.2.10` has not been created yet, and no signed binary archives
are published for `0.2.10`. The earlier public tag `v0.2.9`
(`8a039a75fbb739933ca421afde0da4cfe564726d`) remains untouched as a source-only
tag with no signed binaries. [Build from source](../README.md#install-from-source)
until signed `v0.2.10` assets are published.

## Signing and installation

Both `install.sh` and `install.ps1` default to `0.2.10` and carry the same
RSA-3072 public verification key (`d8904312138b23767279cbccf5e0a32dce83cde8284660530e95b3c39fa9a5ab`).
They require the archive, its SHA-256 checksum and a signature created outside
GitHub with the corresponding private key, and they check the binary version.

## Changes since v0.2.9

- **Release and CI surface checks**: `bench/public-checks/check_native_surface.py`
  skips executable instruction sections in ELF64, Mach-O 64 and PE/COFF
  binaries while continuing to scan embedded strings, data and symbol sections
  (eliminating machine-code false positives without weakening string checks).
- **Failure replay contract**: `bench/public-checks/replay-failures.py` and
  `tests/corpus_failures/rejouer.py` verify `--json --stream` live bytes on
  `stderr` and the single JSON report on `stdout`.
- **Read-only source isolation**: Rust integration tests and publication checks
  write temporary fixtures outside `CARGO_MANIFEST_DIR`, leaving source
  checkouts clean.
- **Public tree hygiene and skills sync**: internal records were removed from
  published fixtures, the embedded RSA-3072 public key is validated as canonical
  SPKI without secret-scanner exclusions, and the shared, Claude and Codex
  skill guides are checked for full synchronization.
- **Windows fixes carried from post-v0.2.9 commits**: PATH preservation and
  separator/provider checks in `install.ps1`, staged/locked executable
  replacement retries, literal script arguments, long local and UNC path
  handling, UTF-16 diagnostics with intact raw archives, and state-file safety.
  See [Windows instructions](WINDOWS.md).
- **Version alignment**: workspace manifests, `Cargo.lock`, npm package
  metadata, plugin manifests, installer defaults, local package checks and
  prepared release documentation are aligned on `0.2.10` without modifying
  `v0.2.9`.

## Validation and limitations

Linux x86_64 release builds, workspace tests (including a Linux symlink
`TMPDIR` simulation of `/var -> /private/var`), native surface checks, failure
replays, WASM packaging dry-run and publication gates pass locally on this
revision.

Before creating the `v0.2.10` tag and publishing signed archives, the
maintainer still needs:

- native Windows execution of `scripts/check-release.ps1`,
  `scripts/test-install-binary.ps1` and `scripts/local-package/build-windows.ps1`
  (or the `windows-latest` CI run);
- native macOS CI runs (`macos-15` and `macos-15-intel`) and prebuilt archive
  installation smoke tests;
- the static Linux musl build and container startup matrix (`debian:12`,
  `ubuntu:20.04`, `ubuntu:22.04`, `alpine:latest`);
- offline signing of the draft archives and clean-machine installation checks
  on each target platform.

See the [release checklist](RELEASE.md) and the earlier
[0.2.9 source tag notes](RELEASE-NOTES-0.2.9.md).
