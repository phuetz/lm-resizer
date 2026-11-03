#!/usr/bin/env python3
"""Scan an explicit source export, including gzip and OCR. Never print matched data.

This is a repeatable detection gate, not a proof that every possible secret or
person can be recognized. Run gitleaks separately with archive decoding enabled.
"""
import argparse
from collections import Counter
import gzip
import json
from pathlib import Path
import re
import subprocess
import sys

PATTERNS = {
    'private_identifiers': r'\bp[a]trice\b|(?<!p)h[u]etz|mini[s]tar|dark[s]tar|\bc[c]as\b|\ba[l]is[eé]\b|\br[a]gchat\b|\ba[g]ile\s?up\b|\bl[i]sa\b|\ba[m]bre\b|\bj[a]de\b',
    'private_network': r'\b(?:192[.]168[.]\d{1,3}[.]\d{1,3}|10[.]\d{1,3}[.]\d{1,3}[.]\d{1,3}|172[.](?:1[6-9]|2\d|3[01])[.]\d{1,3}[.]\d{1,3}|100[.](?:6[4-9]|[7-9]\d|1[01]\d|12[0-7])[.]\d{1,3}[.]\d{1,3})\b',
    'private_key': r'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----\s+[A-Za-z0-9+/=\r\n]{64,}-----END ',
}
EMAIL = re.compile(r'[A-Za-z0-9._%+-]+@([A-Za-z0-9.-]+\.[A-Za-z]{2,})')
# Reserved/example fixture domains and Python decorators in escaped source strings.
EXAMPLE_DOMAINS = {'example.com', 'example.org', 'example.net', 'sub.example.io',
                   'example.iam.gserviceaccount.com', 'app.get', 'app.post', 'app.delete'}
MEDIA = {'.png', '.webp', '.jpg', '.jpeg', '.gif', '.tif', '.tiff', '.bmp'}

def scan(root):
    if not root.is_dir():
        raise ValueError('source export is absent or is not a directory')
    paths = sorted(root.rglob('*'))
    files = [p for p in paths if p.is_file()]
    if not files:
        raise ValueError('source export is empty')
    if any(p.is_symlink() for p in paths):
        raise ValueError('source export contains a symbolic link')
    counts = Counter(files=0, gzip=0, ocr=0, findings=0, example_addresses=0)
    findings = []
    for path in files:
        counts['files'] += 1
        data = path.read_bytes()
        if data.startswith(b'\x1f\x8b'):
            data = gzip.decompress(data)
            counts['gzip'] += 1
        if path.suffix.lower() in MEDIA:
            result = subprocess.run(['tesseract', str(path), 'stdout'], capture_output=True, check=True)
            data += b'\n' + result.stdout
            counts['ocr'] += 1
        text = data.decode('utf-8', errors='replace')
        for category, pattern in PATTERNS.items():
            if re.search(pattern, text, re.I):
                findings.append({'file': str(path.relative_to(root)), 'category': category})
        for match in EMAIL.finditer(text):
            domain = match[1].lower()
            if domain in EXAMPLE_DOMAINS or domain.endswith(('.test', '.invalid', '.example')):
                counts['example_addresses'] += 1
            else:
                findings.append({'file': str(path.relative_to(root)), 'category': 'unclassified_address'})
    counts['findings'] = len(findings)
    return dict(counts), findings

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('export', type=Path)
    args = parser.parse_args()
    try:
        counts, findings = scan(args.export)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        print(json.dumps({'error': type(exc).__name__, 'scan_complete': False}))
        sys.exit(2)
    print(json.dumps({'scan_complete': True, **counts, 'details': findings}, indent=2))
    sys.exit(bool(findings))
