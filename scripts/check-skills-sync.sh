#!/usr/bin/env bash
# The lm-resizer skill lives in three places on purpose:
#   skills/lm-resizer          -> Claude Code plugin (+ `npx skills add phuetz/lm-resizer`)
#   .claude/skills/lm-resizer  -> auto-loaded when this repo is the working project
#   .codex/skills/lm-resizer   -> Codex (frontmatter differs: no allowed-tools/argument-hint, codex client)
# Compare the entire guides, including the examples and the final newline.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
guide=skills/lm-resizer/SKILL.md
if [[ ! -s "$guide" ]] || ! cmp -s "$guide" ".claude/$guide"; then
  echo "skills/lm-resizer/SKILL.md and .claude/skills/lm-resizer/SKILL.md differ — copy one over the other" >&2
  exit 1
fi

# Strip only the two client-specific fields in the opening YAML block.
# Derive the expected Codex text from the common guide, never from the copy.
if ! sed '
  1,/^---$/ {
    /^argument-hint:/d
    /^allowed-tools:/d
  }
  s/--client claude/--client codex/g
  s/`CLAUDE\.md`/`AGENTS.md`/g
  s/a PreToolUse hook/a native Codex hook/g
' "$guide" | cmp -s - ".codex/$guide"; then
  echo ".codex/$guide differs from the expected Codex version of $guide" >&2
  exit 1
fi
echo "skills in sync"
