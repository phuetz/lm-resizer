# LM Resizer 0.2.9 — source tag

The public tag `v0.2.9` points to `8a039a75fbb739933ca421afde0da4cfe564726d`.
No signed binary archives are available for this tag. [Build from source](../README.md#install-from-source)
to use it. The tag and a later checkout can report the same version. Record the
commit when reproducing a result.

## Signing and installation

Both installers carry the same RSA-3072 public key. They require the archive,
its SHA-256 checksum and a signature made with the corresponding private key.
They also verify the executable version. The public key alone cannot produce
a signed release. The v0.2.8 installers had an empty key.

## Changes after the tag

These changes require a later checkout. They are outside `v0.2.9`.

- Windows installation preserves existing PATH entries, handles an empty PATH,
  resolves relative destinations, rejects non-filesystem locations and guards
  against splitting a path at a semicolon. Updates handle shared or locked
  executables and concurrent replacements.
- The CLI preserves literal arguments for command scripts, launches programs
  from long local and UNC paths, and protects unrelated files when writing
  local state. UTF-16 diagnostics are readable while the archive retains the
  original bytes.
- First-run messages explain command invocation, help status and recovery.
  Windows checks exercise the executable, MCP relay, live output, interruption,
  installation and removal. See [Windows instructions](WINDOWS.md).
- Release checks verify the native binary, live stderr and the JSON report
  separately. Test fixtures can run from a read-only source tree.

## Validation and limitations

A fresh installation from signed archives still needs verification on each
target platform. No clean-machine duration is claimed. The [release checklist](RELEASE.md)
covers signing, independent fingerprint verification and platform checks.
Earlier results remain in the [0.2.8 notes](RELEASE-NOTES-0.2.8.md).
