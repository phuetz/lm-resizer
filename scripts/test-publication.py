#!/usr/bin/env python3
"""Focused publication regressions; temporary fixtures never contain real data."""
import importlib.util
import hashlib
import json
import shutil
import zipfile
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('privacy', Path(__file__).with_name('check-public-tree.py'))
privacy = importlib.util.module_from_spec(spec)
spec.loader.exec_module(privacy)

class Privacy(unittest.TestCase):
    def scan_text(self, text):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'fixture.txt').write_text(text)
            return privacy.scan(root)

    def test_user_paths_are_private(self):
        for text in ['/h' + 'ome/' + 'sample/src', '/U' + 'sers/' + 'sample/src',
                     'C:' + chr(92) + 'U' + 'sers' + chr(92) + 'sample\\src', '/d' + 'ata/' + 'sample/src']:
            with self.subTest(path=text):
                self.assertGreater(self.scan_text(text)[0]['findings'], 0)

    def test_approved_copyright_identity(self):
        text = 'Copyright 2026 ' + 'Pat' + 'rice H' + 'uetz / Ag' + 'ile Up'
        self.assertEqual(self.scan_text(text)[0]['findings'], 0)

    def test_private_fixture_name_still_fails(self):
        self.assertGreater(self.scan_text('customer: ' + 'Li' + 'sa')[0]['findings'], 0)

    def test_private_filename_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / ('mini' + 'star.txt')).write_text('ordinary content')
            self.assertGreater(privacy.scan(root)[0]['findings'], 0)

    def test_notice_hash_does_not_hide_private_path(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            data = ('/h' + 'ome/sample/private').encode()
            (root / 'THIRD-PARTY-NOTICES').write_bytes(data)
            (root / 'third-party').mkdir()
            (root / 'third-party/manifest.json').write_text(json.dumps(
                {'notices_sha256': hashlib.sha256(data).hexdigest()}))
            self.assertGreater(privacy.scan(root)[0]['findings'], 0)

class NoticeCoverage(unittest.TestCase):
    def test_missing_dependency_or_package_copy_is_rejected(self):
        root = Path(__file__).resolve().parents[1]
        spec = importlib.util.spec_from_file_location('notices', root / 'scripts/check-third-party-notices.py')
        notices = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(notices)
        with tempfile.TemporaryDirectory() as folder:
            fixture = Path(folder)
            for name in [*notices.COPIES, notices.MANIFEST, 'Cargo.lock',
                         'crates/lm-resizer-core/Cargo.toml', 'crates/lm-resizer-wasm/Cargo.toml',
                         'packages/wasm/package.json', 'scripts/package-release.sh',
                         'scripts/package-release.ps1', 'scripts/package-local.py']:
                target = fixture / name
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(root / name, target)
            notices.check(fixture)
            manifest_path = fixture / notices.MANIFEST
            original = manifest_path.read_bytes()
            manifest = json.loads(original)
            manifest['packages'].pop()
            manifest_path.write_text(json.dumps(manifest))
            with self.assertRaises(ValueError):
                notices.check(fixture)
            manifest_path.write_bytes(original)
            (fixture / notices.COPIES[-1]).write_text('truncated notice')
            with self.assertRaises(ValueError):
                notices.check(fixture)

    def test_artifact_notice_is_required_and_complete(self):
        root = Path(__file__).resolve().parents[1]
        spec = importlib.util.spec_from_file_location('notices', root / 'scripts/check-third-party-notices.py')
        notices = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(notices)
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder) / 'fixture.zip'
            with zipfile.ZipFile(archive, 'w') as output:
                output.writestr('package/package.json', '{}')
                output.writestr('package/LICENSE', 'fixture')
            with self.assertRaises(ValueError):
                notices.check_artifact(root, archive)
            with zipfile.ZipFile(archive, 'a') as output:
                output.writestr('package/THIRD-PARTY-NOTICES', (root / notices.COPIES[0]).read_bytes())
            notices.check_artifact(root, archive)

class PublicPythonSurface(unittest.TestCase):
    def test_repair_keeps_only_exact_packaging_exceptions(self):
        spec = importlib.util.spec_from_file_location('prepare', Path(__file__).with_name('prepare-public-root.py'))
        prepare = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(prepare)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'src').mkdir()
            source = ('fn repository_has_no_python_runtime_surface() {\n'
                      '            if [\n'
                      '                "scripts/check-doc-links.py",\n'
                      '            ].iter() {}\n}\n')
            (root / 'src/main.rs').write_text(source)
            for name in ('scripts/package-local.py', 'scripts/local-package/check-package.py'):
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('# offline packaging\n')
            (root / 'scripts/unexpected.py').write_text('# must remain forbidden\n')
            prepare.repair_packaging_exceptions(root)
            result = (root / 'src/main.rs').read_text()
            expected = source.replace('                "scripts/check-doc-links.py",\n',
                '                "scripts/check-doc-links.py",\n'
                '                "scripts/package-local.py",\n'
                '                "scripts/local-package/check-package.py",\n')
            self.assertEqual(result, expected)
            prepare.repair_packaging_exceptions(root)
            self.assertEqual((root / 'src/main.rs').read_text(), expected)

if __name__ == '__main__':
    unittest.main()
