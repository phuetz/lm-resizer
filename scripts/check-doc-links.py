#!/usr/bin/env python3
"""Check local Markdown and HTML file links in the public source tree."""
from pathlib import Path
from urllib.parse import unquote, urlsplit
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
EXCLUDED = {'.git', '.codeexplorer', '.omx', 'target', 'dist', '_qa', 'node_modules', '__pycache__'}
LINK = re.compile(r'!?\[[^\]]*\]\(([^)]+)\)|(?:href|src)=["\']([^"\']+)["\']', re.I)
failures = []
checked = 0
for file in sorted(ROOT.rglob('*')):
    if not file.is_file() or file.suffix.lower() not in {'.md', '.html'}:
        continue
    if any(part in EXCLUDED for part in file.relative_to(ROOT).parts):
        continue
    fenced = False
    for line_no, line in enumerate(file.read_text(encoding='utf-8').splitlines(), 1):
        if re.match(r'^\s*(```|~~~)', line):
            fenced = not fenced
            continue
        if fenced:
            continue
        for match in LINK.finditer(line):
            raw = (match.group(1) or match.group(2)).strip().split()[0].strip('<>')
            parsed = urlsplit(raw)
            if parsed.scheme or parsed.netloc or not parsed.path or parsed.path.startswith('/'):
                continue
            target = (file.parent / unquote(parsed.path)).resolve()
            checked += 1
            if not target.exists():
                failures.append((file.relative_to(ROOT), line_no, raw))
for file, line, target in failures:
    print(f'{file}:{line}: {target}')
print(f'Local links checked: {checked}; broken: {len(failures)}')
sys.exit(bool(failures))
