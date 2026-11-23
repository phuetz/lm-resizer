#!/usr/bin/env python3
"""Inventory literal URLs and exact destination-dependent verification expressions.

Generate with this script; --check refuses a stale inventory. Expressions are
review references, not mechanical replacement instructions. Repository URLs
and npm identifiers themselves are never rewritten here.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tomllib
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
INVENTORY = 'docs/PUBLICATION-URLS.json'

def canonical(text):
    return text.replace(r'\/', '/').replace('[.]', '.').replace(r'\.', '.')

def literal_url(candidate):
    depth = 0
    for index, char in enumerate(candidate):
        if char == '{':
            depth += 1
        elif char == '}':
            if depth == 0:
                candidate = candidate[:index]
                break
            depth -= 1
        elif char in ')]':
            candidate = candidate[:index]
            break
    return candidate.rstrip('.,;')

def generate(root):
    repository = tomllib.loads((root / 'Cargo.toml').read_text(encoding='utf-8'))['workspace']['package']['repository']
    owner, repo = urlsplit(repository).path.strip('/').removesuffix('.git').split('/')
    related = re.compile(r'https?://(?:github\.com/' + re.escape(owner) + r'(?=[/#?\s"\x27),]|$)|'
                         r'raw\.githubusercontent\.com/' + re.escape(owner + '/' + repo) + r'(?=[/#?\s"\x27),]|$)|'
                         + re.escape(owner + '.github.io/' + repo) + r'(?=[/#?]|$))')
    if (root / '.git').exists():
        files = subprocess.check_output(['git','-C',str(root),'ls-files','-z']).decode().split('\0')
    else:
        excluded = {'.git','target','dist','_qa','.codeexplorer','.omx','node_modules','__pycache__'}
        files = [p.relative_to(root).as_posix() for p in root.rglob('*')
                 if p.is_file() and not excluded.intersection(p.relative_to(root).parts)]
    urls, references = {}, []
    for name in sorted(files):
        if not name or name == INVENTORY or Path(name).suffix == '.gz':
            continue
        data = (root / name).read_bytes()
        if b'\0' in data:
            continue
        for line, text in enumerate(data.decode('utf-8', errors='replace').splitlines(),1):
            normalized = canonical(text)
            if owner + '/' + repo not in normalized and not related.search(normalized):
                continue
            expression = normalized != text
            references.append({'file':name, 'line':line,
                               'kind':'verification_pattern' if expression else 'destination_reference',
                               'text':text})
            if expression:
                continue
            for match in re.finditer(r'''(?:git\+)?https?://[^\s<>"'`]+''', text):
                url = literal_url(match[0])
                if related.match(url.removeprefix('git+')):
                    urls.setdefault(url,[]).append({'file':name,'line':line})
    return {'decision':'Destination pending; URLs unchanged. References include exact verification patterns and npm identifiers; review before replacing.',
            'repository':repository,
            'urls':[{'url':url,'occurrences':refs} for url,refs in sorted(urls.items())],
            'references':references}

def encoded(root):
    return json.dumps(generate(root),indent=2,ensure_ascii=False) + '\n'

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check',action='store_true')
    parser.add_argument('--root',type=Path,default=ROOT)
    args = parser.parse_args()
    expected = encoded(args.root)
    target = args.root / INVENTORY
    if args.check:
        if not target.exists() or target.read_text(encoding='utf-8') != expected:
            parser.exit(1,'FAIL: destination inventory is stale; run scripts/publication-urls.py\n')
    else:
        target.write_text(expected, encoding='utf-8')
    data = json.loads(expected)
    print(f"OK: {len(data['urls'])} URLs, {len(data['references'])} destination references (literal URLs and verification patterns)")
