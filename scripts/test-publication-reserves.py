#!/usr/bin/env python3
"""Regressions for release privacy, archive metadata and notice review."""
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import hashlib
import shutil
import tarfile
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'scripts' / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class RootGate(unittest.TestCase):
    def test_private_export_never_creates_root(self):
        module = load('prepare_reserves', 'prepare-public-root.py')
        original_git = module.git
        archive = io.BytesIO()
        with tarfile.open(fileobj=archive, mode='w') as output:
            data = ('/h' + 'ome/sample/private.txt').encode()
            member = tarfile.TarInfo('planted.txt')
            member.size = len(data)
            output.addfile(member, io.BytesIO(data))

        def git(folder, *args, **kwargs):
            if folder == ROOT:
                if args == ('status', '--porcelain'):
                    return b''
                if args[:1] == ('rev-parse',):
                    return b'0' * 40
                if args[:1] == ('show',):
                    return b'2026-11-14T00:00:00+00:00'
                if args[:1] == ('ls-tree',):
                    return b'planted.txt\0'
            if folder == ROOT and args[:1] == ('archive',):
                return archive.getvalue()
            return original_git(folder, *args, **kwargs)

        (ROOT / '_qa').mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ROOT / '_qa') as folder:
            destination = Path(folder) / 'public'
            with patch.object(module, 'git', git):
                with self.assertRaises((ValueError, AssertionError, subprocess.CalledProcessError)):
                    module.prepare(destination)
            self.assertFalse((destination / 'racine/.git').exists(),
                             'private export reached git init/commit')


class ArchiveHeaders(unittest.TestCase):
    def test_tar_owner_metadata_is_rejected(self):
        module = load('notice_headers', 'check-third-party-notices.py')
        contents = {'lm-resizer': b'fixture', 'LICENSE': b'fixture',
                    'THIRD-PARTY-NOTICES': (ROOT / 'THIRD-PARTY-NOTICES').read_bytes()}
        for fields in [{'uname': 'builder'}, {'gname': 'builder'}, {'uid': 1000}, {'gid': 1000}]:
            with self.subTest(fields=fields), tempfile.TemporaryDirectory() as folder:
                archive = Path(folder) / 'release.tar.gz'
                with tarfile.open(archive, 'w:gz') as output:
                    # A directory header must also be checked.
                    member = tarfile.TarInfo('package')
                    member.type = tarfile.DIRTYPE
                    for key, value in fields.items():
                        setattr(member, key, value)
                    output.addfile(member)
                    for name, data in contents.items():
                        member = tarfile.TarInfo('package/' + name)
                        member.size = len(data)
                        output.addfile(member, io.BytesIO(data))
                with self.assertRaisesRegex(ValueError, 'owner'):
                    module.check_artifact(ROOT, archive)


def notice_fixture(destination, module):
    for name in [*module.COPIES, module.MANIFEST, 'Cargo.lock',
                 'crates/lm-resizer-core/Cargo.toml', 'crates/lm-resizer-wasm/Cargo.toml',
                 'packages/wasm/package.json', 'scripts/package-release.sh',
                 'scripts/package-release.ps1', 'scripts/package-local.py']:
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, target)


def replace_section(root, module, name, license_id, body):
    manifest = json.loads((root / module.MANIFEST).read_text())
    entry = next(e for e in manifest['packages'] if e['name'] == name)
    text = (root / module.COPIES[0]).read_bytes().decode('utf-8')
    marker = f"===== {name} {entry['version']} =====\n"
    start = text.index(marker)
    end = text.find('===== ', start + len(marker))
    if end == -1:
        end = len(text)
    section = marker + f'License: {license_id}\nSource: fixture\n\n--- LICENSE ---\n{body}\n\n'
    data = (text[:start] + section + text[end:]).encode()
    entry['license'] = license_id
    entry['section_sha256'] = hashlib.sha256(section.encode()).hexdigest()
    manifest['notices_sha256'] = hashlib.sha256(data).hexdigest()
    (root / module.MANIFEST).write_text(json.dumps(manifest))
    for copy in module.COPIES:
        (root / copy).write_bytes(data)


class NoticeSections(unittest.TestCase):
    def test_flattened_license_pointer_is_rejected(self):
        module = load('notice_sections', 'check-third-party-notices.py')
        with tempfile.TemporaryDirectory() as folder:
            fixture = Path(folder)
            notice_fixture(fixture, module)
            replace_section(fixture, module, 'plotters', 'MIT', '../LICENSE')
            with self.assertRaisesRegex(ValueError, 'license text'):
                module.check(fixture)


if __name__ == '__main__':
    unittest.main()
