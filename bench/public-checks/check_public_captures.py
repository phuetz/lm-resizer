#!/usr/bin/env python3
"""Reject private identifiers in every tracked public file, including gzip captures.

Vendor sources are upstream evidence and deliberately excluded. Git's tracked
file list excludes build caches and local agent configuration from publication.
Character classes keep the detector itself free of the prohibited identifiers.
"""
import gzip
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[2]
PRIVATE = re.compile(r"p[a]trice|(?<!p)h[u]etz|mini[s]tar|dark[s]tar|192[.]168[.]", re.I)
CORPUS_PRIVATE = re.compile(r"p[h]uetz", re.I)


def check_repository():
    # A source archive has no Git metadata. Never use an enclosing checkout's
    # file list (e.g. an archive extracted under a developer's QA directory).
    if (ROOT / ".git").exists():
        paths = subprocess.check_output(
            ["git", "-c", "core.fsmonitor=false", "ls-files", "-z"],
            cwd=ROOT, stderr=subprocess.DEVNULL,
        ).decode().split("\0")
    else:
        excluded = {".git", "target", "dist", "_qa", ".codeexplorer", ".omx", "node_modules", "__pycache__"}
        paths = []
        import os
        for directory, dirs, files in os.walk(ROOT, followlinks=False):
            dirs[:] = [d for d in dirs if d not in excluded and not (Path(directory) / d).is_symlink()]
            paths.extend(str((Path(directory) / name).relative_to(ROOT)) for name in files)
    failures = []
    for name in paths:
        if not name or name.startswith("vendor/"):
            continue
        path = ROOT / name
        if path.is_symlink() or not path.is_file():
            continue
        data = path.read_bytes()
        if name.endswith(".gz"):
            data = gzip.decompress(data)
        text = data.decode("utf-8", errors="replace")
        # Same approved copyright/author identity as check-public-tree.py.
        # Standalone private first names and identities remain rejected.
        text = re.sub(r"P[a]trice H[u]etz|A[g]ile\s?Up", "", text)
        if PRIVATE.search(text) or (name.endswith(".gz") and CORPUS_PRIVATE.search(text)):
            failures.append(name)
    if failures:
        raise SystemExit("Private identifiers in public files: " + ", ".join(failures))
    print("Public tracked files, including decompressed gzip captures: no private identifiers")


if __name__ == "__main__":
    check_repository()
