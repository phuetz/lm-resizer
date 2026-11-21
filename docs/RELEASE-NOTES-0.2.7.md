# LM Resizer 0.2.7 — release preparation

This release preserves test output, makes recovery and accounting more explicit,
and hardens local configuration, image parsing and the HTTP proxy. It has not
been published by this preparation process.

## Changes

- Recognized test runners, including Cargo and Vitest, return their complete
  output on success and failure (`lossless:test-output`). Exit codes are preserved.
  This intentionally takes precedence over automatic test summaries. Use the
  explicit `summary`, `test` or `err` commands when you request a summary.
- JSON column views validate their decoded content before returning a compact
  representation. File-reading commands preserve the original text. Recovery
  references point to the original captured output.
- Execution statistics count tokens consistently and expose signed net byte
  savings. `entries` and `empty` describe the CCR store; `entries_scope` names
  that scope and `has_activity` includes execution, retrieval and proxy activity.
  Thus an empty CCR store can legitimately coexist with recorded commands.
- Repeated consecutive journalctl short-format records are grouped only when
  their host, unit, PID and message match exactly. The first and last timestamps,
  repetition count and diagnostic lines remain visible. Original output remains
  available through the execution's recovery reference.
- Proxy response reads are bounded; user input and tool arguments are preserved.
  Configuration writes reject unsafe symbolic links. Project-scoped removal
  preserves global configuration. JPEG/GIF parsing rejects truncated images;
  WASM input lengths are checked before forming slices.
- Offline package assembly and acceptance scripts are explicitly allowed by the
  Rust-only runtime check. Python is required for those development scripts,
  not for running the native CLI.

## Validation and limitations

Validation is platform- and revision-specific. Earlier Linux candidate checks
exercised the suite with loopback sockets, including the networking checks in
`api_key_hygiene`, `proxy_security` and `stats_interfaces`. These checks remain
enabled; a restricted host that refuses loopback sockets cannot validate them.
The earlier restricted run is not the final validation status of all Linux hosts.
On 21 November 2026 the full `scripts/check-release.sh` run passed on Linux on the
final candidate tree (1681 Rust tests passed, 0 failed, 2 ignored doctests, ending
with `lm-resizer release check passed`). The 6 November run below is superseded for
Linux; it says nothing about native Windows, SmartScreen, a non-administrator
account or macOS.

The 6 November publication preparation replayed the corrected portable byte
control on Linux: all eight cases passed. Its full workspace run recorded
1626 passed, nine failures at denied socket creation, and two ignored tests.
`check-release.sh` stopped while fetching the pinned comparison archive because
DNS was unavailable. It has not passed through to the signing gate on this host;
the signing-key check, run separately, rejects the intentionally empty key.

Windows x86_64 candidate validation on 5 November used Rust 1.95.0/MSVC:

- The author recorded 441 passed tests, no failures, plus source installation.
- An independent replay recorded 440 passed and one failure: ripgrep was absent
  from that replay's PATH. This is a prerequisite limitation, not a fully green
  independent Windows suite. Git and ripgrep must be available for the full run.
- Native PowerShell/cmd producers, accented paths, CRLF, exit-code propagation
  and byte-for-byte tee recovery were exercised. The portable Python byte
  contract still needs its own native-Windows replay after the control fix.

Portable checks on Linux do not constitute native Windows execution. Re-run the
full release checks on the exact final publication tree and each claimed platform;
prior results do not certify a later tree or a signed download.

Large failing Vitest output is deliberately not reduced automatically. Synthetic
fixtures exercise preservation of bytes and failure exit codes; they do not
constitute a real Vitest execution or a compression improvement.
Journal grouping currently handles English short timestamps only; other formats
and nonidentical messages may remain unreduced.

The local source archive is **unsigned**. Windows source validation is described
above; **macOS was not executed**. Installer
signature verification requires the maintainer's release key and signed release
assets. The source archive is not an installer or a validated binary package.
The local proxy does not authenticate local clients; see [SECURITY](../SECURITY.md).
No universal compression ratio or provider billing savings are promised.
