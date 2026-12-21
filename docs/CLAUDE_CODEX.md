# Using lm-resizer With Claude Code Or Codex

lm-resizer is intentionally opt-in. Nothing rewrites commands until you
explicitly install hook config. Claude Code and Codex can use it in these
practical ways:

1. MCP compression tools
2. explicit `lm-resizer exec -- ...` command wrapping
3. project hook instructions in `CLAUDE.md` or `AGENTS.md`
4. experimental native hook config and an offline-testable hook handler;
   activation depends on the agent version and event protocol
5. a drop-in **skill** (the bundled `skills/lm-resizer` folder)
   that teaches the agent when to wrap, how to recover raw output, and how to
   report savings — copy it to `.claude/skills/lm-resizer` or
   `.codex/skills/lm-resizer` in your project, or your home skills directory

Choose MCP for explicit tool calls, `install-hooks` for project instructions that guide an agent, and `init-native-hooks` for native event hooks where the client supports them. Native hook behavior depends on the client version.

## Install

Follow the [guide](GUIDE.md#install-from-source) for official Rustup setup and native build prerequisites. The earlier v0.2.9 and v0.2.10 tags have source only, and 0.2.11 is prepared without signed archives yet. Both installers pin the public verification key. Use an existing checkout of the prepared revision. Then, once Rustup is on PATH, build and
install from its root. Source builds require Rust 1.91 or newer for the CLI (core/wasm: 1.89; pinned toolchain: 1.95.0), Git and native C/C++ build tools (MSVC C++ tools and Windows SDK in Visual Studio Build Tools on Windows):

Linux/macOS (Bash):

```bash
# Rust is required (1.91+). If `cargo --version` fails, install it first:
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.95.0
. "$HOME/.cargo/env"
cargo install --quiet --path . --locked --root "$HOME/.local"
export PATH="$HOME/.local/bin:$PATH"
lm-resizer --version
```

Windows (PowerShell):

```powershell
$installRoot = Join-Path $env:USERPROFILE '.local'
cargo install --quiet --path . --locked --root "$installRoot"
$env:Path = "$installRoot\bin;$env:Path"
lm-resizer --version
```

Then add MCP configuration (Claude Code writes project `.mcp.json`; Codex always writes user `~/.codex/config.toml`):

```bash
lm-resizer install --client claude --scope project
lm-resizer install --client codex --scope global
```

For Claude Code's user scope, `lm-resizer install --client claude --scope
global` updates `~/.claude.json` (or `$CLAUDE_CONFIG_DIR/.claude.json` when
that variable is nonempty). It preserves the other JSON values and replaces
an existing registry atomically. Concurrent edits by Claude Code or another
program are not serialized; close those programs before changing the registry.
Earlier versions wrote `~/.mcp.json` for this scope. That file is left for the
user to inspect rather than automatically changing an unknown configuration.

For several project clients at once (Claude, Cursor and VS Code; this does not change Codex global configuration):

```bash
lm-resizer install --client all --scope project --project-dir .
```

Run the project commands from your repository directory (`.`), or replace `.` with its actual path. The Codex installer replaces an existing `[mcp_servers.lm_resizer]` table without a backup. Save your user configuration first. `--scope project` with `--client all` does not change Codex global configuration.

Check the environment:

```bash
lm-resizer doctor --json
```

## Use Explicit Command Compression

For noisy commands, ask the agent to run through `exec`. The search example requires ripgrep (`rg`); the Kubernetes example requires `kubectl` and a configured cluster. Neither is installed by LM Resizer:

```bash
lm-resizer exec -- cargo build
lm-resizer exec --stream -- cargo build
lm-resizer exec -- rg -n "TODO|FIXME" .
lm-resizer exec --json -- kubectl get pods -A  # requires kubectl and a configured cluster
```

`exec` runs the command, keeps useful errors and summaries, stores recoverable
raw output for large or failed commands, then sends the filtered text through
the normal compression pipeline.

## Add Project Instructions

To copy the bundled skill in Windows PowerShell, run from the source checkout
or the extracted release archive. Set `$project` to your project directory;
the destination skill folder must not already exist. No Bash is required:

```powershell
$project = 'C:\your-project'
$skills = Join-Path $project '.codex\skills'
New-Item -ItemType Directory -Force -Path $skills | Out-Null
Copy-Item -LiteralPath '.\skills\lm-resizer' -Destination $skills -Recurse
```

Use `.claude\skills` instead for Claude Code. Copying the skill only installs
instructions; it does not activate MCP or automatic hooks.

Install reversible agent instructions and generate the helper docs and scripts:

```bash
lm-resizer install-hooks --client codex --project-dir . --force
lm-resizer install-hooks --client claude --project-dir . --force
```

To generate helpers alone without changing `AGENTS.md` or `CLAUDE.md`, use `lm-resizer init-hooks --project-dir . --force`.

Remove them later with:

```bash
lm-resizer uninstall-hooks --client all --project-dir .
```

The installer edits only the marked lm-resizer block. The helpers use
`rewrite` and `rewrite-shell` to recommend an `lm-resizer exec -- ...` command;
they do not execute target commands.

`rewrite-shell` may rewrite independent segments joined by `&&`, `||`, or `;`.
It shares the PreToolUse refusal: a command whose stdout or stderr is redirected
(`>`, `>>`, `2>`, `&>`, `>&`), consumed by a pipe (including `| tee` and `|&`),
fed by a here-document, captured by `$(...)` or backticks, or interactive is
returned unchanged. Interactive includes editors, pagers and REPLs, and every
command that can prompt or run until stopped, read from `argv`: `git
push|pull|fetch|clone`, every `docker run|exec`, `compose run|exec` (even with
`-T`), `ssh`, `sudo`, Terraform without `-input=false`, `pytest --pdb`… A command
whose output `exec` would return as is (a script such as `npm test` or
`make run-server`, `php -S`, `git credential`) is not rewritten either
([full list](KNOWN-MISSES.md)). Wrapping those forms used to glue the redirect onto
`lm-resizer exec`, so the file or the next program received the reduced view.
The hook is stricter: any shell operator, including `&&`, leaves the whole line raw.

## Add Native Hook Config

Generate experimental project-local hook config:

```bash
lm-resizer init-native-hooks --client all --project-dir .
```

This writes `.codex/hooks.json` and `.claude/settings.json`. File generation
and the handler can be tested locally; automatic execution and rewriting in
a running Claude/Codex agent have not been verified. Confirm support for the
configuration and events in your agent version before relying on them.
An existing file is refused unless you pass `--force`, which overwrites the
whole file: back up and merge any existing settings yourself.
`uninstall-hooks` removes guidance blocks, generated helpers under
`.lm-resizer/hooks`, and a native hook config file only when its contents still
match what `init` / `init-native-hooks` would write; `--client all` covers the
five clients (Codex, Claude, Gemini, Copilot, Cursor). `lm-resizer uninstall
--client <client> --scope <scope>` removes the MCP entry written by `install`.
A divergent hand-edited
file is left alone; restore or delete it yourself if needed. Repeating
`install-hooks` or `init` with identical content is a no-op success.
The generated config wires `lm-resizer hook` on two `Bash` events:

On Windows, these `Bash` events do not establish automatic wrapping of
PowerShell or cmd.exe commands. Use explicit `lm-resizer exec -- ...` wrapping
in those shells; installing the skill or hook files alone does not prove
that the running agent will invoke them.

- `PreToolUse` — if the command is supported (git, cargo build, tsc, rg, …),
  the hook emits `updatedInput` rewriting it to `lm-resizer exec -- <cmd>`, so
  the model sees the filtered, compressed output in place of the raw dump. The
  command line is preserved verbatim (quoting and backslashes intact), the hook
  never re-wraps its own `exec` invocations, and an unsupported or unparseable
  command emits nothing — the command runs raw. It never blocks.
  For Claude Code the hook sends no `permissionDecision`, so the normal approval prompt
  applies to the rewritten command; only Codex receives `permissionDecision: allow`
  (Codex needs it, otherwise it runs the original command). Permission rules match the
  command text, so a rule written for the original, such as `deny` on `Bash(cargo build)`,
  does **not** match `lm-resizer exec -- cargo build`: add a deny rule on the wrapped form too
  (`Bash(*exec -- cargo build*)`) or do not install the hook. See `SECURITY.md`.
Existing unmodified generated configurations can be migrated by rerunning
`init-native-hooks` for the same client. For edited configurations, remove only
LM Resizer's `PostToolUse` entry manually, preserving other hooks and settings.
Older PostToolUse calls are harmless: they do not add savings to history.

Recognized tests (including cargo test, pytest and vitest) pass through unchanged
on success and failure (`lossless:test-output`); PreToolUse does not rewrite them.

## Audit Existing Sessions

If no sessions exist yet, `discover-sessions --agent all --markdown` reports
missing known directories. Once sessions exist, inspect their output:

```bash
lm-resizer discover ~/.claude/projects --recursive --markdown
lm-resizer discover ~/.codex --recursive --json
```

Windows PowerShell (native command arguments do not expand `~`; use the explicit profile path):

```powershell
lm-resizer discover "$env:USERPROFILE\.claude\projects" --recursive --markdown
lm-resizer discover "$env:USERPROFILE\.codex" --recursive --json
```

Explicit paths must exist. The discover command scans logs and session JSON for command/output pairs
without executing anything.

## Review Savings

```bash
lm-resizer stats --markdown
lm-resizer tee list --json
lm-resizer tee read e3b0c44298fc
```

`tee list` shows modification dates in UTC and orders archives from newest to oldest. Archives
are content-addressed, so a reused archive keeps its file date. Take `<id>` from the
`[tee:<id>]` line of the view, from the `tee_hint` field of a `--json` report, or from the list.

Use `tee` only when you need the original raw output that was compressed out of
the agent-facing response.

`stats` reports exact text token counts using **tiktoken-rs / o200k_base** for
new `exec` and MCP proxy records. JSON separates `tokens_saved` and
`measured_commands` from unmeasured historical records; only those historical
records retain `estimated_tokens_saved` with the explicit legacy bytes / 4
method. These reference counts do not measure provider billing. See
[the counting method](TOKEN-STATISTICS.md).

The HTTP proxy stores recoverable originals for Anthropic Messages, OpenAI Chat
Completions and Responses. Compressed live-zone blocks carry `<<ccr:HASH>>`;
retrieve the original from `/retrieve/HASH` or `lm-resizer retrieve HASH` using
the same store. Repeated prose uses the native repetition compressor (unique
prose remains unchanged). OAuth and subscription requests are classified from
inbound headers and conservatively pass through without body compression.
