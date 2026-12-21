# LM Resizer 0.2.11

`0.2.11` contains the same program as the source tag
[`v0.2.10`](RELEASE-NOTES-0.2.10.md), with a new release signing key. The tags
`v0.2.9` and `v0.2.10` stay untouched as source-only tags.

## Signing and installation

Both `install.sh` and `install.ps1` default to `0.2.11` and carry the same
RSA-3072 public verification key. Its SHA-256 over DER SubjectPublicKeyInfo is
`3997d05275e5f4b3b7dac5066719be3628532d13f1e42e5e65a01246ac7a3abc`.
They require the archive, its SHA-256 checksum and a signature created outside
GitHub with the corresponding private key, and they check the binary version.

The passphrase of the earlier key
(`d8904312138b23767279cbccf5e0a32dce83cde8284660530e95b3c39fa9a5ab`) was lost
before it signed any release. That key did not leak, and no published archive
depends on it.

## Changes since v0.2.10

- **New public key** in both installers and in the [release guide](RELEASE.md).
- **`scripts/sign-release.sh --passphrase-file FILE`** reads the passphrase from
  a file instead of the terminal. It refuses a file that other accounts can open
  and never displays the passphrase. The installer verification bench covers a
  correct passphrase, a wrong one and a file open to others.
- **Windows release check**: the scan for third-party product names no longer
  reads the addresses of a valid x64 exception table as text. Everything else in
  the executable is still scanned, and an invalid table is scanned in full.
- **Version alignment** of manifests, `Cargo.lock`, npm metadata, plugin
  manifests, installer defaults and documentation.

## Validation and limitations

The binary archives are built by GitHub Actions for Linux x86_64 (static),
macOS arm64, macOS x86_64 and Windows x86_64, then signed outside GitHub. The
Windows executable has no Authenticode signature, so Windows may show a warning.
The npm package is not part of this release.

See the [release checklist](RELEASE.md) and the earlier
[0.2.10 source tag notes](RELEASE-NOTES-0.2.10.md).
