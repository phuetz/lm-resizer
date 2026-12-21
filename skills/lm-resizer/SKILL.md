---
name: lm-resizer
description: Keep noisy command output (tests, builds, package managers, diffs, logs, large JSON) out of the context window by running it through lm-resizer. Use whenever a shell command is likely to print more than a screen, when a previous command flooded the conversation, or when the user asks to save tokens. Use the local archive to recover the original bytes.
argument-hint: "[command to wrap]"
allowed-tools: Bash(lm-resizer *), Bash(*/lm-resizer *), Read
---

# lm-resizer — protect the context budget

LM Resizer runs a command locally and can reduce supported output. Keep the child’s exit code and use the local archive when exact bytes matter.

## Binary

Check `lm-resizer --version`. Build the CLI with `cargo build --release` in a source checkout. If it is unavailable, run the command normally and report that the wrapper was missing.

## When to wrap a command

Use `exec` for long builds, package manager logs, direct diffs and large JSON output. Skip short commands such as `pwd` and interactive programs.

Recognized test runners such as `cargo test`, `pytest` and `npm test` keep the raw body on both success and failure. Wrap them when you need an archive or the exit status in JSON. Do not count on a shorter transcript.

## How to wrap

```bash
lm-resizer exec --raw-on-failure -- cargo build --release
lm-resizer exec --raw-on-failure -- npm test
lm-resizer exec --raw-on-failure --stream -- cargo build --release
lm-resizer exec --raw-on-failure --json --stream -- cargo build
```

Use `--raw-on-failure` to keep failure output. With `--stream`, the live body appears once. With `--json --stream`, stderr carries the live output and stdout contains one JSON report with the `output` view, `exit_code`, counts and any `tee_hint`. Separate streams preserve order within each stream only.

Preview a rewrite without running it: `lm-resizer rewrite <command>` / `lm-resizer rewrite-shell '<full shell line>'`.

## Recovering the full output

Read the ID from `[tee:<id>]`, JSON `tee_hint` (`[raw: <id>]`) or `tee list`. Check the archive before quoting exact output.

```bash
lm-resizer tee list                 # raw recovery files written by exec
lm-resizer tee read <id>            # print one of them
lm-resizer retrieve <ccr-hash>      # fetch an offloaded blob by its CCR key (shown in the compressed output)
```

For large archives, use `lm-resizer tee read --help` to choose a range. Report any missing archive explicitly.

## Measuring what you saved

```bash
lm-resizer stats --json
```

Use a baseline or a dedicated state directory to measure a single task. Report measured byte and token counts separately. Test fixtures can contribute synthetic activity to the totals.

## MCP tools (if the server is installed)

`lm_resizer_compress`, `lm_resizer_tool_output` (post-execution reduction of output you already have; never runs commands), `lm_resizer_retrieve`, `lm_resizer_stats`. Install once per project: `lm-resizer install --client claude --scope project`.

## Automatic mode (optional, reversible)

- `lm-resizer install-hooks --client claude --project-dir .` adds a marked, reversible guidance block to `CLAUDE.md`.
- `lm-resizer init-native-hooks --client claude --project-dir .` installs a PreToolUse hook that routes supported commands through `exec` automatically. Remove with `uninstall-hooks`.

## Guardrails

- Never hide a failure: `--raw-on-failure` on every wrapped command.
- Never present compressed output as the complete output; say it was filtered and how to recover the raw version.
- Do not wrap interactive commands or commands that need a TTY.
