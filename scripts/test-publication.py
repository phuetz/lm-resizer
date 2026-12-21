#!/usr/bin/env python3
"""Focused publication regressions; temporary fixtures never contain real data."""
import importlib.util
import io
import gzip
import tarfile
from unittest.mock import patch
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
    def test_windows_benchmark_manifests_match_published_bytes(self):
        root = Path(__file__).resolve().parents[1] / 'bench/native'
        for folder in ('windows-20261107', 'windows-first-client-20261109',
                       'windows-first-client-20261109/reprise'):
            base = root / folder
            manifest = json.loads((base / 'manifest.json').read_text())
            entries = manifest['raw_logs'] if isinstance(manifest, dict) else manifest
            for entry in entries:
                with self.subTest(file=str(base / entry['file'])):
                    data = (base / entry['file']).read_bytes()
                    raw = gzip.decompress(data) if data.startswith(b'\x1f\x8b') else data
                    actual = {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest(),
                              'gzip_sha256': hashlib.sha256(data).hexdigest(),
                              'raw_bytes': len(raw), 'raw_sha256': hashlib.sha256(raw).hexdigest()}
                    for key, value in actual.items():
                        if key in entry:
                            self.assertEqual(entry[key], value, key)
        base = root / 'windows-20261107'
        for run in json.loads((base / 'runs.json').read_text()):
            if 'public_log' in run:
                raw = gzip.decompress((base / run['public_log']).read_bytes())
                self.assertEqual(run['public_raw_bytes'], len(raw))
                self.assertEqual(run['public_raw_sha256'], hashlib.sha256(raw).hexdigest())
        base = root / 'windows-first-client-20261109'
        summary = json.loads((base / 'test-summary.json').read_text())
        debug = gzip.decompress((base / 'debug.raw.log.gz').read_bytes())
        self.assertEqual(next(row['raw_sha256'] for row in summary if row['suite'] == 'debug'),
                         hashlib.sha256(debug).hexdigest())

    def test_fleet_paths_in_plain_and_gzip(self):
        # Exercise the complete scanner without creating or deleting fixtures.
        root = Path('/synthetic-public-tree')
        separators = [chr(92), chr(92) * 2, chr(92) * 4, '/', chr(92) + '/']
        payloads = {}
        expected = set()
        for index, separator in enumerate(separators):
            path = ('D:' + separator + 'fl' + 'otte' + separator + 'run-42'
                    + separator + 'source').encode()
            for suffix, data in [('txt', path), ('gz', gzip.compress(path))]:
                name = f'fixture-{index}.{suffix}'
                payloads[root / name] = data
                expected.add(name)
        safe = ('C:' + chr(92) + 'fl' + 'ottex' + chr(92) + 'demo').encode()
        payloads[root / 'control.txt'] = safe
        with patch.object(Path, 'is_dir', return_value=True), \
             patch.object(Path, 'rglob', return_value=list(payloads)), \
             patch.object(Path, 'is_file', autospec=True,
                          side_effect=lambda path: path in payloads), \
             patch.object(Path, 'is_symlink', return_value=False), \
             patch.object(Path, 'read_bytes', autospec=True,
                          side_effect=lambda path: payloads[path]):
            counts, findings = privacy.scan(root)
        self.assertEqual(counts['gzip'], len(separators))
        self.assertEqual({item['file'] for item in findings
                          if item['category'] == 'internal_run_path'}, expected)
        self.assertEqual(counts['findings'], len(expected))

    def test_build_paths_and_internal_records(self):
        for text, category in [
            ('.fl' + 'otte/qa/run', 'internal_run_path'),
            ('src' + chr(92) * 2 + '.om' + 'x' + chr(92) + 'logs', 'internal_run_path'),
            (r'D:\dev' + r'\rustup', 'internal_run_path'),
            ('code-explorer-' + 'usage.json', 'internal_record'),
            ('lm-resizer-' + 'stats.json', 'internal_record'),
            ('branch: sol/' + 'win-check', 'internal_record'),
            ('author: Gr' + 'ok', 'internal_record'),
            ('Bu' + 'ddy', 'internal_record'),
        ]:
            with self.subTest(text=text), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                (root / 'record.gz').write_bytes(gzip.compress(text.encode()))
                self.assertEqual(privacy.scan(root)[1],
                                 [{'file': 'record.gz', 'category': category}])
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for name in ['nested/_qa/file', 'bench/native/windows-example/review.json']:
                path = root / name
                path.parent.mkdir(parents=True)
                path.write_bytes(b'{}')
            counts, findings = privacy.scan(root)
            self.assertEqual(counts['findings'], 2)
            self.assertEqual({row['category'] for row in findings}, {'internal_record'})
        self.assertEqual(self.scan_text('target/qa/fixture.json .om' + 'x2')[0]['findings'], 0)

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

    def test_source_export_ignores_nested_python_caches(self):
        # Field test of 2026-11-23 (G3): a first check-release.sh run leaves
        # scripts/__pycache__/*.pyc, which embed the builder's paths; the second
        # run on the same source export then always failed.
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            leaked = ('/h' + 'ome/sample/src').encode()
            for cache in ['__pycache__', 'scripts/__pycache__', 'bench/public-checks/__pycache__',
                          'scripts/.pytest_cache']:
                (root / cache).mkdir(parents=True)
                (root / cache / 'module.cpython-312.pyc').write_bytes(b'\x00' + leaked)
            (root / 'scripts/tool.py').write_text('print("ok")\n')
            self.assertEqual(privacy.scan(root, source=True)[0]['findings'], 0)
            # Only generated caches are skipped: a nested source file is still scanned.
            (root / 'scripts/notes.txt').write_bytes(leaked)
            self.assertGreater(privacy.scan(root, source=True)[0]['findings'], 0)

    def test_source_export_inventory_ignores_generated_dist(self):
        # Field test of 2026-11-23: after a full check-release.sh run on a source
        # export, dist/<package>/ holds copies of README.md and docs; the next
        # run counted them and refused the tracked inventory as stale.
        spec = importlib.util.spec_from_file_location(
            'publication_urls', Path(__file__).with_name('publication-urls.py'))
        urls = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(urls)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'Cargo.toml').write_text(
                '[workspace.package]\nrepository = "https://github.com/example/demo"\n')
            line = 'See https://github.com/example/demo/releases\n'
            (root / 'README.md').write_text(line)
            (root / 'dist/demo-1.0-linux/docs').mkdir(parents=True)
            (root / 'dist/demo-1.0-linux/README.md').write_text(line)
            (root / 'dist/demo-1.0-linux/docs/GUIDE.md').write_text(line)
            files = [ref['file'] for ref in urls.generate(root)['references']]
            self.assertEqual(files, ['Cargo.toml', 'README.md'])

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

class ExportPreflight(unittest.TestCase):
    def setUp(self):
        spec = importlib.util.spec_from_file_location('prepare_preflight', Path(__file__).with_name('prepare-public-root.py'))
        self.prepare = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.prepare)

    def archive(self, extra=None, source=None):
        source = source or ('fn repository_has_no_python_runtime_surface() {\n'
            '    if [\n        // Offline check, never a runtime dependency.\n'
            '        "scripts/check.py",].iter()\n'
            '    .any(|relative| path == root.join(relative)) {}\n}\n')
        files = {'src/main.rs': source, 'scripts/check.py': '# offline check\n'}
        files.update(extra or {})
        data = io.BytesIO()
        with tarfile.open(fileobj=data, mode='w') as tar:
            for name, content in files.items():
                encoded = content.encode()
                member = tarfile.TarInfo(name)
                member.size = len(encoded)
                tar.addfile(member, io.BytesIO(encoded))
        return data.getvalue()

    def test_exact_exception_is_accepted(self):
        self.prepare.check_python_surface(self.archive())

    def test_unlisted_file_and_forbidden_manifest_are_rejected(self):
        for name in ['scripts/other.py', 'elsewhere/check.py', 'requirements.txt']:
            with self.subTest(name=name):
                with self.assertRaisesRegex(ValueError, 'unapproved Python surface'):
                    self.prepare.check_python_surface(self.archive({name: '# forbidden'}))

    def test_unknown_test_structure_fails_closed(self):
        with self.assertRaisesRegex(ValueError, 'exact Python exceptions'):
            self.prepare.check_python_surface(self.archive(source='fn changed_contract() {}'))

    def test_standard_export_rejects_before_creating_output(self):
        archive = self.archive({'scripts/unexpected.py': '# not allowed'})
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            output = root / '_qa' / 'export'
            def fake_git(folder, *args, **kwargs):
                if args[0] == 'status':
                    return b''
                if args[0] == 'rev-parse':
                    return b'fixture-head\n'
                if args[0] == 'archive':
                    return archive
                raise AssertionError(f'export continued after bad surface: {args}')
            with patch.object(self.prepare, 'ROOT', root), patch.object(self.prepare, 'git', fake_git):
                with self.assertRaisesRegex(ValueError, 'unapproved Python surface'):
                    self.prepare.prepare(output)
            self.assertFalse(output.exists())

if __name__ == '__main__':
    unittest.main()
