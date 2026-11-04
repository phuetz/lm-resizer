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

The local Linux suite was exercised with offline dependencies. Nine networking
checks cannot run in the restricted validation environment: loopback socket
creation fails with `Operation not permitted`, before application assertions.
The affected checks remain enabled and must be run on an unrestricted Linux host:

- `api_key_hygiene`: `key_from_environment_is_not_forwarded_in_argv`,
  `key_from_flag_is_not_forwarded_to_the_proxy_argv`,
  `key_file_must_be_private_and_is_not_forwarded_in_argv`.
- `proxy_security`: `browser_requests_from_another_origin_never_reach_the_upstream`,
  `clients_without_a_foreign_origin_still_reach_the_upstream`,
  `upstream_redirect_is_not_followed_with_the_api_key`,
  `request_with_a_foreign_host_header_is_refused`,
  `non_loopback_listen_requires_an_explicit_flag`.
- `stats_interfaces`: `http_stats_matches_cli_with_exec_history`.

Large failing Vitest output is deliberately not reduced automatically. A
synthetic 215,374-byte fixture retained all bytes and its failure exit code;
this does not constitute a real Vitest execution or a compression improvement.
Journal grouping currently handles English short timestamps only; other formats
and nonidentical messages may remain unreduced.

The local source archive is **unsigned**. No Windows build or runtime was
validated in this final preparation; **macOS was not executed**. Installer
signature verification requires the maintainer's release key and signed release
assets. The source archive is not an installer or a validated binary package.
The local proxy does not authenticate local clients; see [SECURITY](../SECURITY.md).
No universal compression ratio or provider billing savings are promised.
