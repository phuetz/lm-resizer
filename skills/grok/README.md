# Grok skill (LM Resizer)

https://github.com/phuetz/lm-resizer

```bash
./scripts/install-grok-skill.sh --target grok
./scripts/install-grok-skill.sh --target codex
```

If a destination file differs, the installer skips the entire copy, including
repairs for missing files. Use `--force` to back up the destination before
copying. Run `grok inspect --json` to check discovery. The installer only copies
the requested skill. It does not configure an MCP client.
