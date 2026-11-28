#!/usr/bin/env python3
"""Assemble two existing binaries without building, signing or publishing."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import zipfile


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--linux', required=True, type=Path)
    p.add_argument('--windows', required=True, type=Path)
    p.add_argument('--provenance', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    root = Path(__file__).resolve().parents[1]
    subprocess.run(['python3', str(root / 'scripts/check-third-party-notices.py')], check=True)
    source = root / 'scripts/local-package'
    provenance = json.loads(args.provenance.read_text())
    provenance['package_source_head'] = subprocess.check_output(
        ['git', '-C', str(root), 'rev-parse', 'HEAD'], text=True).strip()
    provenance['signed'] = False
    provenance['assembly_sources_sha256'] = {
        'scripts/package-local.py': sha(Path(__file__).read_bytes()),
        **{f'scripts/local-package/{name}': sha((source / name).read_bytes())
           for name in ['manage-linux.sh', 'manage-windows.ps1', 'LIRE-MOI.md']},
    }
    payload = {}
    for platform, binary, manager in [
        ('linux-x86_64', args.linux, 'manage-linux.sh'),
        ('windows-x86_64', args.windows, 'manage-windows.ps1'),
    ]:
        name = 'lm-resizer.exe' if platform.startswith('windows') else 'lm-resizer'
        data = binary.read_bytes()
        if sha(data) != provenance['binaries'][platform]['sha256']:
            raise SystemExit(f'Binary provenance mismatch: {platform}')
        files = {name: data, manager: (source / manager).read_bytes(),
                 'LICENSE': (root / 'LICENSE').read_bytes(),
                 'THIRD-PARTY-NOTICES': (root / 'THIRD-PARTY-NOTICES').read_bytes(),
                 'LIRE-MOI.md': (source / 'LIRE-MOI.md').read_bytes()}
        if platform.startswith('windows'):
            files[manager] = files[manager].replace(b'\r\n', b'\n').replace(b'\n', b'\r\n')
        files['SHA256SUMS'] = ''.join(f'{sha(data)}  {name}\n' for name, data in sorted(files.items())).encode()
        payload.update({f'{platform}/{name}': data for name, data in files.items()})
    payload['LIRE-MOI.md'] = (source / 'LIRE-MOI.md').read_bytes()
    payload['PROVENANCE.json'] = (json.dumps(provenance, ensure_ascii=False, indent=2) + '\n').encode()
    for name in ['CLI-REFERENCE.md', 'TOKEN-STATISTICS.md', 'KNOWN-MISSES.fr.md', 'WINDOWS.md']:
        payload[f'docs/{name}'] = (root / 'docs' / name).read_bytes()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    # Exclusive creation: never replace an already delivered artifact.
    with zipfile.ZipFile(args.output, 'x', compression=zipfile.ZIP_DEFLATED, compresslevel=6) as archive:
        for name, data in sorted(payload.items()):
            entry = zipfile.ZipInfo(name, date_time=(2026, 11, 3, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.external_attr = (0o100755 if name.endswith(('.sh', '.exe', '/lm-resizer')) else 0o100644) << 16
            archive.writestr(entry, data)
    subprocess.run(['python3', str(root / 'scripts/check-third-party-notices.py'),
                    '--artifact', str(args.output)], check=True)
    digest = sha(args.output.read_bytes())
    with args.output.with_suffix(args.output.suffix + '.sha256').open('x') as sidecar:
        sidecar.write(f'{digest}  {args.output.name}\n')
    print(json.dumps({'archive': str(args.output), 'sha256': digest,
                      'bytes': args.output.stat().st_size, 'files': len(payload)}, indent=2))


if __name__ == '__main__':
    main()
