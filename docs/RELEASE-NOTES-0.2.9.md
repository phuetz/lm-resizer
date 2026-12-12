# LM Resizer 0.2.9 — signed binary release preparation

Prepared 2026-12-09. This is the first planned binary release since v0.2.6.
The published v0.2.8 installers have an empty release key and refuse archives;
the published tag must not be changed.

## Signing and installation

- The maintainer signs release archives outside GitHub with RSA-3072/SHA-256;
  the private key stays outside the repository and GitHub.
- Linux/macOS and Windows installers verify the archive’s SHA-256 checksum, its signature against the
  embedded public key, and the binary version before installation.
- Both installer URLs and the source clone instructions are pinned to v0.2.9.
  The empty key intentionally blocks installation and draft preparation until
  the maintainer sets the real public key in a separate commit and publishes
  signed assets. An installer fetched from the eventual tag trusts that tag.

## Validation and limitations

[Release checklist](RELEASE.md) describes the signing, fingerprint, immutable
release and platform installation checks. This preparation does not establish
that assets have been published, that a maintainer key exists, or that signed
installation has been exercised on clean Linux, macOS and Windows accounts.
First-install duration has not been measured. The previous release's recorded
checks remain in the [0.2.8 notes](RELEASE-NOTES-0.2.8.md).
