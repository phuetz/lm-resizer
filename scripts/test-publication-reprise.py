#!/usr/bin/env python3
"""Regression tests for the independent publication review."""
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]

def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

class FrozenEvidence(unittest.TestCase):
    def test_historical_hashes(self):
        folder = ROOT / 'bench' / ('r' + 'tk-parity')
        results = json.loads(gzip.decompress((folder / 'results.json.gz').read_bytes()))
        self.assertEqual(hashlib.sha256((folder / 'corpus.json.gz').read_bytes()).hexdigest(), results['corpus_sha256'])
        views = json.loads(gzip.decompress((folder / 'views.json.gz').read_bytes()))
        if isinstance(views, dict):
            views = views['cases']
        by_id = {case['id']:case for case in results['cases']}
        checked = 0
        for view in views:
            for field, hashes in [('lm_view','lm_hashes'), ('reference','reference_hashes')]:
                if field in view:
                    self.assertIn(hashlib.sha256(view[field].encode()).hexdigest(), by_id[view['id']][hashes], view['id'])
                    checked += 1
        self.assertEqual(checked, 122)

class PrivacyContract(unittest.TestCase):
    def test_anonymous_paths_and_rest_routes(self):
        privacy = load('privacy_reprise', 'scripts/check-public-tree.py')
        for content in ['/h' + 'ome/user/project', '/U' + 'sers/user/project',
                        '/u' + 'sers/sample.record', 'C:' + chr(92) + 'Users' + chr(92) + 'user' + chr(92) + 'project']:
            with self.subTest(content=content), tempfile.TemporaryDirectory() as folder:
                path = Path(folder)
                (path / 'example.txt').write_text(content)
                self.assertEqual(privacy.scan(path)[0]['findings'], 0)
        for username in ['user2','user.name','user-extra']:
            with self.subTest(username=username), tempfile.TemporaryDirectory() as folder:
                path = Path(folder)
                (path / 'example.txt').write_text('/h' + 'ome/' + username + '/project')
                self.assertGreater(privacy.scan(path)[0]['findings'], 0)

class SourceAndWindowsArchives(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.notices = load('notices_reprise', 'scripts/check-third-party-notices.py')
        cls.notice = (ROOT / 'THIRD-PARTY-NOTICES').read_bytes()

    def test_nonpublic_source_member_is_covered_by_workspace_notices(self):
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder) / 'source.tar'
            contents = {'Cargo.toml':b'[workspace]\nmembers=["bench"]\n[package]\nname="sample"\n',
                        'LICENSE':b'fixture', 'THIRD-PARTY-NOTICES':self.notice,
                        'bench/Cargo.toml':b'[package]\nname="private-bench"\npublish=false\n'}
            with tarfile.open(archive, 'w') as output:
                for name, data in contents.items():
                    member = tarfile.TarInfo(name); member.size = len(data)
                    output.addfile(member, io.BytesIO(data))
            self.notices.check_artifact(ROOT, archive)

    def test_publishable_crate_and_binary_require_adjacent_notices(self):
        for name, data in [('core/Cargo.toml',b'[package]\nname="public-core"\n'),
                           ('bin/lm-resizer.exe',b'fixture')]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as folder:
                archive = Path(folder) / 'missing.zip'
                with zipfile.ZipFile(archive, 'w') as output:
                    output.writestr('Cargo.toml', '[workspace]\nmembers=["core"]\n')
                    output.writestr('LICENSE', 'fixture')
                    output.writestr('THIRD-PARTY-NOTICES',self.notice)
                    output.writestr(name,data)
                with self.assertRaises(ValueError):
                    self.notices.check_artifact(ROOT,archive)

    def test_windows_zip_separators(self):
        with tempfile.TemporaryDirectory() as folder:
            archive = Path(folder) / 'windows.zip'
            with zipfile.ZipFile(archive,'w') as output:
                for name,data in [('lm-resizer.exe',b'fixture'),('LICENSE',b'fixture'),('THIRD-PARTY-NOTICES',self.notice)]:
                    output.writestr('product' + chr(92) + name,data)
            self.notices.check_artifact(ROOT,archive)

    def test_capture_fixture_is_explicitly_nonpublishable(self):
        manifest = tomllib.loads((ROOT/'bench/capture-src/rust/Cargo.toml').read_text())
        self.assertIs(manifest['package'].get('publish'),False)

class DestinationInventory(unittest.TestCase):
    def test_inventory_covers_raw_urls_profiles_and_guard_patterns(self):
        inventory = json.loads((ROOT/'docs/PUBLICATION-URLS.json').read_text())
        files = {ref['file'] for item in inventory['urls'] for ref in item['occurrences']}
        files.update(ref['file'] for ref in inventory.get('references',[]))
        required = {'docs/RELEASE.md','docs/WINDOWS.md','scripts/check-release-version.cjs',
                    'scripts/check-readme-install.sh','scripts/test-source-install-docs.cjs',
                    'scripts/check-skills-sync.sh','.claude-plugin/marketplace.json','.claude-plugin/plugin.json'}
        self.assertFalse(required-files, sorted(required-files))
        raw = [item for item in inventory['urls'] if 'raw.githubusercontent.com/' in item['url']]
        self.assertGreaterEqual(len(raw),3)
        profiles = [item for item in inventory['urls'] if item['url']==inventory['repository'].rsplit('/',1)[0]]
        self.assertEqual(len(profiles),1)
        self.assertGreaterEqual(len(profiles[0]['occurrences']),2)

    def test_shell_expansion_delimiter_is_not_part_of_url(self):
        inventory = json.loads((ROOT/'docs/PUBLICATION-URLS.json').read_text())
        urls = [item['url'] for item in inventory['urls'] if any(ref['file']=='install.sh' for ref in item['occurrences'])]
        self.assertTrue(urls)
        self.assertTrue(all(not url.endswith('$version}') for url in urls),urls)

if __name__ == '__main__':
    unittest.main()
