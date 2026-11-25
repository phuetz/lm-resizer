#!/usr/bin/env python3
"""Offline gate for locked Rust dependencies and all shipping notice copies.

To refresh: --generate --registry <cargo-registry-src> [--registry <extra-src>].
The inventory deliberately covers the entire lockfile, including optional,
platform, build and test dependencies; it cannot miss a delivered Rust crate.
External runtimes downloaded by optional features need their own artifact review.
"""
import argparse
import hashlib
import tarfile
import zipfile
from pathlib import PurePosixPath
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
COPIES = ['THIRD-PARTY-NOTICES', 'crates/lm-resizer-core/THIRD-PARTY-NOTICES',
          'crates/lm-resizer-wasm/THIRD-PARTY-NOTICES', 'packages/wasm/THIRD-PARTY-NOTICES']
MANIFEST = 'third-party/manifest.json'
INTRO = '''Third-party notices — LM Resizer

This inventory covers every external package in Cargo.lock, including optional,
platform-specific, build and development dependencies. Not every listed package
is linked into every artifact. Upstream notices are reproduced without edits.
For r-efi, the MIT alternative is selected; no LGPL linking is required.
option-ext is MPL-2.0: its unmodified source is available at the exact crate URL
listed below. Optional downloaded runtimes (magika/ONNX) require an additional
artifact review before distribution; their binaries are not included here.

Inspiré d'un outil de filtrage de sorties de commandes sous licence Apache-2.0, nommé dans bench/NOTICES.md. Aucun code de ce projet n’est inclus dans le produit.
Inspiré de Headroom (Apache-2.0). Les stratégies de vues structurées sont réécrites indépendamment en Rust.

Les plans de code Rust utilisent syn 2 et proc-macro2 (MIT OR Apache-2.0) et conservent les tranches de source originales.
`smart --ast` embarque tree-sitter 0.25, tree-sitter-python 0.25, tree-sitter-javascript 0.25, tree-sitter-typescript 0.23 et tree-sitter-language 0.1 (MIT), ainsi que streaming-iterator 0.1 (MIT OR Apache-2.0) ; l'analyse se fait localement, sans modèle ni réseau.
Les dépendances de comparaison et leurs licences sont documentées dans bench/.

Composants embarqués : libsqlite3-sys / SQLite (domaine public, bundled), ring
(ISC / MIT / OpenSSL, voir ses notices tierces), tiktoken-rs (MIT) et blake3
(CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception).
HuggingFace est optionnel (--features hf-tokenizer) : tokenizers (Apache-2.0),
hf-hub (Apache-2.0). Le moteur fancy-regex remplace Oniguruma ; aucun C++
esaxx n'est compilé. paste et number_prefix, transitifs optionnels, portent
des avis de maintenance RustSec RUSTSEC-2024-0436 et RUSTSEC-2025-0119.
La feature magika, désactivée par défaut, télécharge le runtime ONNX à la
compilation via ort/download-binaries ; son activation est un choix explicite.

'''

def digest(data):
    return hashlib.sha256(data).hexdigest()

def locked(root):
    return sorted((p for p in tomllib.loads((root / 'Cargo.lock').read_text())['package']
                   if 'source' in p), key=lambda p: (p['name'], p['version']))

def require_permitted_license(name, expression):
    """There must be a complete SPDX choice with no GPL/LGPL obligation."""
    tokens = re.findall(r'[A-Za-z0-9.+-]+|[()/]', expression)
    index = 0

    def take():
        nonlocal index
        if index >= len(tokens):
            raise ValueError('incomplete license expression')
        token = tokens[index]
        index += 1
        return token

    def atom():
        token = take()
        if token == '(':
            value = either()
            if take() != ')':
                raise ValueError('unbalanced license expression')
            return value
        if token in {'AND', 'OR', 'WITH', ')', '/'}:
            raise ValueError('expected license identifier')
        value = 'GPL' not in token.upper()
        if index < len(tokens) and tokens[index] == 'WITH':
            take()
            exception = take()
            if exception in {'AND', 'OR', 'WITH', '(', ')', '/'}:
                raise ValueError('expected license exception')
        return value

    def both():
        value = atom()
        while index < len(tokens) and tokens[index] == 'AND':
            take()
            right = atom()
            value = value and right
        return value

    def either():
        value = both()
        while index < len(tokens) and tokens[index] in {'OR', '/'}:
            take()
            right = both()
            value = value or right
        return value

    try:
        if re.sub(r'\s+', '', expression) != ''.join(tokens):
            raise ValueError('unknown license syntax')
        permitted = either()
        if index != len(tokens) or not permitted:
            raise ValueError('no GPL-free license choice')
    except ValueError as exc:
        raise ValueError(f'license review required: {name} {expression}') from exc


def require_license_text(name, texts):
    # A flattened upstream symlink such as ../LICENSE is not a license.
    # The shortest complete upstream text in this lockfile is over 700 bytes.
    if not any(len(text.strip()) >= 200 for text in texts):
        raise ValueError(f'no substantial upstream license text: {name}')


def generate(root, registries):
    supplements = json.loads((root / 'third-party/supplement-sources.json').read_text())
    chunks = [INTRO]
    entries = []
    for package in locked(root):
        name, version = package['name'], package['version']
        candidates = [r / f'{name}-{version}' for r in registries]
        folder = next((p for p in candidates if (p / 'Cargo.toml').is_file()), None)
        if folder is None:
            raise ValueError(f'missing registry source: {name} {version}')
        metadata = tomllib.loads((folder / 'Cargo.toml').read_text())['package']
        license_id = metadata.get('license', '')
        require_permitted_license(name, license_id)
        files = [(str(f.relative_to(folder)), f.read_bytes()) for f in sorted(folder.rglob('*'))
                 if f.is_file() and f.name.lower().startswith(
                     ('license', 'licence', 'notice', 'copying', 'copyright', 'unlicense', 'authors'))]
        for extra in supplements:
            if (extra['package'], extra['version']) == (name, version):
                files.append((extra['url'], (root / extra['file']).read_bytes()))
        require_license_text(name, [data.decode('utf-8') for _, data in files])
        url = f'https://static.crates.io/crates/{name}/{name}-{version}.crate'
        section = f'===== {name} {version} =====\nLicense: {license_id}\nSource: {url}\n'
        for label, data in files:
            section += f'\n--- {label} ---\n' + data.decode('utf-8')
            if not section.endswith('\n'):
                section += '\n'
        section += '\n'
        chunks.append(section)
        entries.append({**package, 'license': license_id,
                        'section_sha256': digest(section.encode()),
                        'license_files': [{'source': label, 'sha256': digest(data)} for label, data in files]})
    notice = ''.join(chunks).encode()
    for copy in COPIES:
        (root / copy).write_bytes(notice)
    manifest = {'lock_sha256': digest((root / 'Cargo.lock').read_bytes()),
                'notices_sha256': digest(notice), 'packages': entries}
    (root / MANIFEST).write_text(json.dumps(manifest, indent=2) + '\n')

def check(root):
    manifest = json.loads((root / MANIFEST).read_text())
    expected = [(p['name'], p['version'], p['source'], p['checksum']) for p in locked(root)]
    actual = [(p['name'], p['version'], p['source'], p['checksum']) for p in manifest['packages']]
    if expected != actual or manifest['lock_sha256'] != digest((root / 'Cargo.lock').read_bytes()):
        raise ValueError('dependency inventory differs from Cargo.lock; regenerate notices')
    for copy in COPIES:
        data = (root / copy).read_bytes()
        if digest(data) != manifest['notices_sha256']:
            raise ValueError(f'notice missing, incomplete or stale: {copy}')
    text = (root / COPIES[0]).read_bytes().decode('utf-8')
    for index, entry in enumerate(manifest['packages']):
        require_permitted_license(entry['name'], entry['license'])
        marker = f"===== {entry['name']} {entry['version']} =====\n"
        start = text.index(marker)
        following = manifest['packages'][index + 1:index + 2]
        end = text.index(f"===== {following[0]['name']} {following[0]['version']} =====\n", start + len(marker)) if following else -1
        section = text[start:end if end != -1 else len(text)]
        require_license_text(entry['name'], re.split(r'\n--- [^\n]+ ---\n', section)[1:])
        if digest(section.encode()) != entry['section_sha256']:
            raise ValueError(f"incomplete dependency notice: {entry['name']}")
    # Cargo allowlists and npm must actually carry the self-contained notice.
    for crate in ['crates/lm-resizer-core', 'crates/lm-resizer-wasm']:
        include = tomllib.loads((root / crate / 'Cargo.toml').read_text())['package']['include']
        if 'THIRD-PARTY-NOTICES' not in include or 'LICENSE' not in include:
            raise ValueError(f'Cargo package omits notices/license: {crate}')
    files = json.loads((root / 'packages/wasm/package.json').read_text())['files']
    if 'THIRD-PARTY-NOTICES' not in files:
        raise ValueError('npm files omits notices')
    for script in ['scripts/package-release.sh', 'scripts/package-release.ps1', 'scripts/package-local.py']:
        if 'THIRD-PARTY-NOTICES' not in (root / script).read_text():
            raise ValueError(f'packaging recipe omits notices: {script}')
    print(f'OK: {len(expected)} locked third-party packages, 4 identical notice copies, shipping recipes')

def check_artifact(root, artifact):
    if zipfile.is_zipfile(artifact):
        with zipfile.ZipFile(artifact) as archive:
            items = [(n, archive.read(n)) for n in archive.namelist() if not n.endswith(('/', '\\'))]
    else:
        with tarfile.open(artifact) as archive:
            for member in archive.getmembers():
                if member.uname or member.gname or member.uid != 0 or member.gid != 0:
                    raise ValueError('artifact has non-neutral tar owner metadata')
            items = [(m.name, archive.extractfile(m).read()) for m in archive.getmembers() if m.isfile()]
    members = {}
    for name, data in items:
        normalized = PurePosixPath(name.replace('\\', '/'))
        if normalized.is_absolute() or '..' in normalized.parts or str(normalized) in members:
            raise ValueError('unsafe or duplicate archive member')
        members[str(normalized)] = data
    if any(PurePosixPath(name).name == 'LICENSE' and not data.strip()
           for name, data in members.items()):
        raise ValueError('artifact has empty LICENSE')
    notices = [n for n in members if PurePosixPath(n).name == 'THIRD-PARTY-NOTICES']
    if not notices:
        raise ValueError('artifact omits third-party notices')
    for name in notices:
        if members[name] != (root / COPIES[0]).read_bytes():
            raise ValueError(f'artifact has incomplete notice: {name}')
    payloads = [n for n in members if PurePosixPath(n).name in
                {'lm-resizer', 'lm-resizer.exe', 'lm_resizer_wasm.wasm', 'Cargo.toml', 'package.json'}]
    if not payloads:
        raise ValueError('artifact has no recognized product payload')
    for name in payloads:
        parent = PurePosixPath(name).parent
        if PurePosixPath(name).name == 'Cargo.toml':
            package = tomllib.loads(members[name].decode('utf-8')).get('package', {})
            if package.get('publish') is False:
                # Internal source-only crates may use the enclosing workspace's
                # licenses. A standalone crate archive still needs its own pair.
                covered = False
                for ancestor in parent.parents:
                    manifest_name = str(ancestor / 'Cargo.toml')
                    manifest = tomllib.loads(members.get(manifest_name, b'').decode('utf-8'))
                    if ('workspace' in manifest and str(ancestor / 'LICENSE') in members
                            and str(ancestor / 'THIRD-PARTY-NOTICES') in notices):
                        covered = True
                        break
                if covered:
                    continue
        if str(parent / 'THIRD-PARTY-NOTICES') not in notices or str(parent / 'LICENSE') not in members:
            raise ValueError(f'payload lacks adjacent license/notices: {name}')
    print(f'OK: artifact {artifact.name}, {len(notices)} complete notice copies')

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--generate', action='store_true')
    parser.add_argument('--artifact', type=Path)
    parser.add_argument('--registry', type=Path, action='append', default=[])
    args = parser.parse_args()
    try:
        if args.generate:
            generate(args.root, args.registry)
        check(args.root)
        if args.artifact:
            check_artifact(args.root, args.artifact)
    except (OSError, ValueError, KeyError) as exc:
        print(f'FAIL: {exc}', file=sys.stderr)
        sys.exit(1)
