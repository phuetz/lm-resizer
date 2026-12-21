#!/usr/bin/env python3
"""Scan an explicit source export, including gzip and OCR. Never print matched data.

This is a repeatable detection gate, not a proof that every possible secret or
person can be recognized. Run gitleaks separately with archive decoding enabled.
"""
import argparse
import base64
from collections import Counter
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

PATTERNS = {
    'private_identifiers': r'\bp[a]trice\b|(?<!p)h[u]etz|mini[s]tar|dark[s]tar|\bc[c]as\b|\ba[l]is[eé]\b|\br[a]gchat\b|\bl[i]sa\b|\ba[m]bre\b|\bj[a]de\b',
    # Unix /Users is case-sensitive: lowercase /users is also a REST route.
    # "user" is the anonymization marker pinned by native_contract.rs.
    # Inline flags retain this policy even when the caller uses re.I.
    'user_path': (r'(?-i:(?<![A-Za-z0-9_./])(?:file://)?/'
                  r'(?:(?:export/|var/)?h[o]me|U[s]ers|mnt/[A-Za-z]/U[s]ers)/'
                  r'(?!user(?=[^A-Za-z0-9_.-]|$))[A-Za-z0-9_.-]+'
                  r'|(?<![A-Za-z0-9_./])/r[o]ot(?:/|$)'
                  r'|(?<![A-Za-z0-9_./])/d[a]ta/[A-Za-z0-9_.-]+)'
                  r'|(?i:[A-Za-z]:[\\/]+U[s]ers[\\/]+)'
                  r'(?-i:(?!user(?=[^A-Za-z0-9_.-]|$))[A-Za-z0-9_.-]+)'),
    'internal_run_path': (r'[A-Za-z]:[\\/]+(?:fl[o]tte\b|d[e]v[\\/]+(?:cargo|rustup)\b)'
                          r'|\.(?:fl[o]tte|om[x])\b'),
    'internal_record': (r'\b(?:code-explorer-us[a]ge|lm-resizer-st[a]ts)\.json\b'
                        r'|\bs[o]l/win-|\bb[u]ddy\b'
                        r'|\bauthor:\s*(?:gr[o]k|cl[a]ude|co[d]ex)\b'),
    'private_network': r'\b(?:192[.]168[.]\d{1,3}[.]\d{1,3}|10[.]\d{1,3}[.]\d{1,3}[.]\d{1,3}|172[.](?:1[6-9]|2\d|3[01])[.]\d{1,3}[.]\d{1,3}|100[.](?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])[.]\d{1,3}[.]\d{1,3})\b',
    'private_key': r'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----\s+[A-Za-z0-9+/=\r\n]{64,}-----END ',
}
EMAIL = re.compile(r'[A-Za-z0-9._%+-]+@([A-Za-z0-9.-]+\.[A-Za-z]{2,})')
# Reserved/example fixture domains and Python decorators in escaped source strings.
EXAMPLE_DOMAINS = {'example.com', 'example.org', 'example.net', 'sub.example.io',
                   'example.iam.gserviceaccount.com', 'app.get', 'app.post', 'app.delete'}
# The maintainer's public business contact, printed on the overview. Exact address and
# folder only: any other address there, or this one elsewhere, is still reported.
OVERVIEW = 'docs/plaquette/'
OVERVIEW_CONTACT = 'contact' + '@' + 'agile-up.com'
MEDIA = {'.png', '.webp', '.jpg', '.jpeg', '.gif', '.tif', '.tiff', '.bmp'}
# Overview pictures read word by word before publication. Exact bytes only: a changed
# picture goes back through OCR, and the check stops where OCR is not installed.
REVIEWED_PICTURES = {
    OVERVIEW + 'lm-resizer.en.webp': 'd084f630d724d8fca3b375b28d3224d7d80c63a3b71904a4c63a1cb2aaa80dd1',
    OVERVIEW + 'lm-resizer.fr.webp': 'c4712a2a4a38cf29db6dfa277e1bb0d61a3ca2da978e74e7dd16fa3d71d28f89',
}

def text_views(data):
    """Expose common text encodings without printing any matched data."""
    views = [data.decode('utf-8', errors='replace')]
    if data.startswith((b'\xff\xfe', b'\xfe\xff')):
        views.append(data.decode('utf-16', errors='replace'))
    elif data.count(b'\0') >= max(2, len(data) // 5):
        views.extend(data.decode(encoding, errors='replace')
                     for encoding in ('utf-16le', 'utf-16be'))
    encoded = re.compile(r'(?<![A-Za-z0-9+/_-])[A-Za-z0-9+/_-]{16,}={0,2}(?![A-Za-z0-9+/_=-])')
    for text in tuple(views):
        for match in encoded.finditer(text):
            token = match[0]
            try:
                decoded = base64.b64decode(token + '=' * (-len(token) % 4),
                                           altchars=b'-_', validate=True).decode('utf-8')
            except (ValueError, UnicodeError):
                continue
            if '@' in decoded and all(c.isprintable() or c.isspace() for c in decoded):
                views.append(decoded)
    # JSON permits escaped solidus even outside a fully parseable JSON document.
    return '\n'.join(views).replace(r'\/', '/')


def scan(root, source=False):
    if not root.is_dir():
        raise ValueError('source export is absent or is not a directory')
    if source and (root / '.git').exists():
        tracked = subprocess.check_output(['git', '-C', str(root), 'ls-files', '-z']).decode()
        paths = [root / name for name in tracked.split('\0') if name]
    else:
        paths = sorted(root.rglob('*'))
        if source:
            # A source export has no Git metadata; exclude only generated output.
            # Python caches appear at any depth (scripts/__pycache__ after a first
            # check-release.sh run): match them on every path part, not only the first.
            paths = [p for p in paths
                     if p.relative_to(root).parts[0] not in
                     {'.git', 'target', 'dist', '_qa', '.codeexplorer'}
                     and not {'__pycache__', '.pytest_cache'} & set(p.relative_to(root).parts)]
    files = [p for p in paths if p.is_file()]
    if not files:
        raise ValueError('source export is empty')
    if any(p.is_symlink() for p in paths):
        raise ValueError('source export contains a symbolic link')
    counts = Counter(files=0, gzip=0, ocr=0, findings=0, example_addresses=0,
                     overview_contact=0, reviewed_pictures=0)
    findings = []
    # Only exact generated upstream notice bytes are public third-party data.
    # No file-name-only or address-domain exception can suppress private data.
    manifest_path = root / 'third-party/manifest.json'
    manifest = json.loads(manifest_path.read_text()) if manifest_path.is_file() else {}
    public_hash = manifest.get('notices_sha256')
    supplement_hashes = {item['sha256'] for pkg in manifest.get('packages', [])
                         for item in pkg.get('license_files', [])}

    for path in files:
        counts['files'] += 1
        data = path.read_bytes()
        if data.startswith(b'\x1f\x8b'):
            data = gzip.decompress(data)
            counts['gzip'] += 1
        relative = path.relative_to(root).as_posix()
        if REVIEWED_PICTURES.get(relative) == hashlib.sha256(data).hexdigest():
            counts['reviewed_pictures'] += 1
        elif path.suffix.lower() in MEDIA:
            result = subprocess.run(['tesseract', str(path), 'stdout'], capture_output=True, check=True)
            data += b'\n' + result.stdout
            counts['ocr'] += 1
        if ('_qa' in path.relative_to(root).parts or
                re.fullmatch(r'bench/native/windows[^/]*/review\.json', relative)):
            findings.append({'file': relative, 'category': 'internal_record'})
        text = relative + '\n' + text_views(data)
        public_notice = (path.name == 'THIRD-PARTY-NOTICES' and
                         hashlib.sha256(data).hexdigest() == public_hash)
        public_supplement = (path.is_relative_to(root / 'third-party/licenses') and
                             hashlib.sha256(data).hexdigest() in supplement_hashes)
        if public_notice or public_supplement:
            counts['public_notice_files'] += 1
            counts['public_notice_addresses'] += len(EMAIL.findall(text))
        # Approved copyright/author identity; standalone fixture names still fail.
        text = re.sub(r'P[a]trice H[u]etz|A[g]ile\s?Up', '', text)

        for category, pattern in PATTERNS.items():
            if re.search(pattern, text, re.I):
                findings.append({'file': str(path.relative_to(root)), 'category': category})
        for match in EMAIL.finditer(text):
            if public_notice or public_supplement:
                continue
            domain = match[1].lower()
            if domain in EXAMPLE_DOMAINS or domain.endswith(('.test', '.invalid', '.example')):
                counts['example_addresses'] += 1
            elif relative.startswith(OVERVIEW) and match[0] == OVERVIEW_CONTACT:
                counts['overview_contact'] += 1
            else:
                findings.append({'file': str(path.relative_to(root)), 'category': 'unclassified_address'})
    counts['findings'] = len(findings)
    return dict(counts), findings

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('export', type=Path)
    parser.add_argument('--source', action='store_true',
                        help='scan tracked checkout files, or source export without generated output')
    args = parser.parse_args()
    try:
        counts, findings = scan(args.export, source=args.source)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        print(json.dumps({'error': type(exc).__name__, 'scan_complete': False}))
        sys.exit(2)
    print(json.dumps({'scan_complete': True, **counts, 'details': findings}, indent=2))
    sys.exit(bool(findings))
