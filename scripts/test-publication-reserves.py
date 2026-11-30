#!/usr/bin/env python3
"""Regressions for release privacy, archive metadata and notice review."""
import importlib.util
import base64
import io
import os
import json
from pathlib import Path
import subprocess
import sys
import hashlib
import shutil
import tarfile
import tempfile
import unittest
import zipfile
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



class PackageTar(unittest.TestCase):
    def preflight(self, tar, gtar=None, epoch='1700000000', source_root=ROOT):
        # Exercise the actual recipe's preflight with real archive tools, before
        # any build or staging. The complete recipe is also run in release QA.
        script = (ROOT / 'scripts/package-release.sh').read_text()
        (ROOT / '_qa').mkdir(exist_ok=True)
        preflight = script.split('python3 "$root/scripts/check-third-party-notices.py"', 1)[0]
        with tempfile.TemporaryDirectory(dir=ROOT / '_qa') as folder:
            folder = Path(folder)
            for name in ['dirname', 'grep', 'git']:
                (folder / name).symlink_to(shutil.which(name))
            (folder / 'tar').symlink_to(tar)
            if gtar:
                (folder / 'gtar').symlink_to(gtar)
            env = dict(os.environ, PATH=str(folder))
            env.pop('SOURCE_DATE_EPOCH', None)
            if epoch is not None:
                env['SOURCE_DATE_EPOCH'] = epoch
            return subprocess.run(['/bin/sh', '-c', preflight + '\nprintf "selected=%s epoch=%s\\n" "$archive_tar" "${commit_date:-unset}"',
                                   str(source_root / 'scripts/package-release.sh')],
                                  env=env, text=True, capture_output=True)

    def tools(self):
        bsd = os.environ.get('LMR_TEST_BSDTAR') or shutil.which('bsdtar')
        if not bsd and sys.platform == 'darwin':
            bsd = shutil.which('tar')
        gnu = next((tool for name in ['tar', 'gtar'] if (tool := shutil.which(name))
                    and 'GNU tar' in subprocess.check_output([tool, '--version'], text=True)), None)
        if not bsd or not gnu:
            self.skipTest('real bsdtar and GNU tar required (LMR_TEST_BSDTAR may name bsdtar)')
        return bsd, gnu

    def test_bsd_tar_selects_gnu_alias(self):
        bsd, gnu = self.tools()
        result = self.preflight(bsd, gnu)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('selected=gtar', result.stdout)

    def test_missing_or_non_gnu_alias_refuses_before_build(self):
        bsd, _ = self.tools()
        for gtar in [None, bsd]:
            with self.subTest(gtar=gtar):
                result = self.preflight(bsd, gtar)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('GNU tar is required', result.stderr)

    def test_gnu_tar_works_without_alias(self):
        _, gnu = self.tools()
        result = self.preflight(gnu)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('selected=tar', result.stdout)


    def test_source_export_accepts_explicit_epoch_without_git(self):
        _, gnu = self.tools()
        with tempfile.TemporaryDirectory(dir=ROOT / '_qa') as folder:
            source_root = Path(folder)
            (source_root / 'scripts').mkdir()
            result = self.preflight(gnu, epoch='1700000000', source_root=source_root)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn('epoch=1700000000', result.stdout)

    def test_git_checkout_defaults_to_commit_date(self):
        _, gnu = self.tools()
        result = self.preflight(gnu, epoch=None)
        expected = subprocess.check_output(['git', '-C', str(ROOT), 'show', '-s', '--format=%ct', 'HEAD'], text=True).strip()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('epoch=' + expected, result.stdout)

    def test_source_export_requires_epoch_instead_of_parent_git_date(self):
        _, gnu = self.tools()
        # This directory has no .git but is inside a checkout. Git discovery
        # must not accidentally borrow the enclosing repository's date.
        with tempfile.TemporaryDirectory(dir=ROOT / '_qa') as folder:
            source_root = Path(folder)
            (source_root / 'scripts').mkdir()
            result = self.preflight(gnu, epoch=None, source_root=source_root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('SOURCE_DATE_EPOCH', result.stderr)

    def test_invalid_epoch_refuses_before_build(self):
        _, gnu = self.tools()
        for epoch in ['', '-1', '1.5', 'yesterday']:
            with self.subTest(epoch=epoch):
                result = self.preflight(gnu, epoch=epoch)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('SOURCE_DATE_EPOCH', result.stderr)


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


class MinorGuards(unittest.TestCase):
    def test_empty_product_license_is_rejected(self):
        module = load('notice_empty', 'check-third-party-notices.py')
        for payload in ['lm-resizer', 'bench/Cargo.toml']:
            with self.subTest(payload=payload), tempfile.TemporaryDirectory() as folder:
                archive = Path(folder) / 'empty.zip'
                with zipfile.ZipFile(archive, 'w') as output:
                    output.writestr('Cargo.toml', '[workspace]\nmembers=["bench"]\n')
                    output.writestr('LICENSE', '  \n')
                    output.writestr('THIRD-PARTY-NOTICES', (ROOT / 'THIRD-PARTY-NOTICES').read_bytes())
                    output.writestr(payload, '[package]\nname="fixture"\npublish=false\n')
                with self.assertRaisesRegex(ValueError, 'empty LICENSE'):
                    module.check_artifact(ROOT, archive)

    def test_gpl_is_refused_during_check_including_and(self):
        module = load('notice_gpl', 'check-third-party-notices.py')
        for license_id in ['GPL-3.0-only', '(MIT OR Apache-2.0) AND GPL-3.0-only',
                           'MIT AND (Apache-2.0 OR LGPL-2.1-only) AND GPL-2.0-only']:
            with self.subTest(license_id=license_id), tempfile.TemporaryDirectory() as folder:
                fixture = Path(folder)
                notice_fixture(fixture, module)
                replace_section(fixture, module, 'plotters', license_id,
                                (ROOT / 'third-party/licenses/plotters-0.3.7-LICENSE-MIT').read_text())
                with self.assertRaisesRegex(ValueError, 'license review required'):
                    module.check(fixture)

    def test_permissive_spdx_alternatives_are_accepted(self):
        module = load('notice_spdx', 'check-third-party-notices.py')
        for expression in ['MIT OR GPL-3.0-only', '(GPL-3.0-only AND MIT) OR Apache-2.0',
                           'MIT/Apache-2.0', 'Apache-2.0 WITH LLVM-exception',
                           'MIT AND (Apache-2.0 OR GPL-3.0-only)']:
            with self.subTest(expression=expression):
                module.require_permitted_license('fixture', expression)

    def test_windows_scripts_use_cargo_target_directory(self):
        for name in ['check-release.ps1', 'package-release.ps1',
                     'smoke-proxy-preview.ps1', 'build-wasm.ps1',
                     'sign-windows-release.ps1', 'local-package/build-windows.ps1']:
            with self.subTest(script=name):
                script = (ROOT / 'scripts' / name).read_text()
                self.assertIn('Get-CargoTargetDirectory', script)
                self.assertNotRegex(script, r'target[\\/]release[\\/]lm-resizer')
        helper = (ROOT / 'scripts/cargo-target-dir.ps1').read_text()
        self.assertIn('cargo metadata --format-version 1 --no-deps', helper)
        self.assertIn('target_directory', helper)

    def test_windows_release_has_shared_controls(self):
        shell = (ROOT / 'scripts/check-release.sh').read_text()
        ps = (ROOT / 'scripts/check-release.ps1').read_text()
        import re
        shared = set(re.findall(r'(?:scripts|bench/public-checks)/[A-Za-z0-9_.-]+\.(?:cjs|py)', shell))
        self.assertFalse({s for s in shared if s not in ps})
        for control in ['check-binary-paths.cjs $binary',
                        'check_native_surface.py $binary',
                        'test-install-grok-skill.sh', 'check-readme-install.sh']:
            self.assertIn(control, ps)



class ExportInventory(unittest.TestCase):
    def test_export_inventory_is_portable_and_utf8(self):
        module = load('export_inventory', 'publication-urls.py')
        with tempfile.TemporaryDirectory() as folder:
            fixture = Path(folder)
            (fixture / 'docs').mkdir()
            repository = 'https://github.com/' + 'sample/project'
            (fixture / 'Cargo.toml').write_text(
                '[workspace.package]\nrepository="' + repository + '"\n', encoding='utf-8')
            (fixture / 'docs/note.md').write_text(repository + '/releases — été\n', encoding='utf-8')
            expected = module.encoded(fixture)
            inventory = json.loads(expected)
            self.assertIn('docs/note.md', {ref['file'] for ref in inventory['references']})
            (fixture / module.INVENTORY).write_text(expected, encoding='utf-8')
            # The generated inventory must never inventory itself, including on
            # Windows where filesystem separators differ from inventory names.
            self.assertEqual(module.encoded(fixture), expected)
            result = subprocess.run([sys.executable, str(ROOT / 'scripts/publication-urls.py'),
                                     '--root', str(fixture), '--check'], capture_output=True,
                                    env=dict(os.environ, PYTHONUTF8='0'))
            self.assertEqual(result.returncode, 0, result.stderr)


class EncodedPrivacy(unittest.TestCase):
    def scan_bytes(self, content):
        module = load('encoded_privacy', 'check-public-tree.py')
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            (path / 'fixture.txt').write_bytes(content)
            return module.scan(path)[0]['findings']

    def test_extra_personal_path_forms(self):
        for path in ['file://' + '/h' + 'ome/sample/src',
                     '/export/' + 'h' + 'ome/sample/src',
                     '/' + 'r' + 'oot/private', '/var/' + 'h' + 'ome/sample/src',
                     '/mnt/c/' + 'U' + 'sers/sample/src',
                     ('/h' + 'ome/sample/src').replace('/', chr(92) + '/')]:
            with self.subTest(path=path):
                self.assertGreater(self.scan_bytes(path.encode()), 0)

    def test_encoded_email_forms(self):
        mail = ('unit.sample' + '@' + 'unclassified-fixture.net')
        for content in [base64.b64encode(mail.encode()), mail.encode('utf-16le'),
                        mail.encode('utf-16be'), mail.encode('utf-16')]:
            with self.subTest(content=content):
                self.assertGreater(self.scan_bytes(content), 0)

    def test_examples_and_lowercase_rest_routes_stay_allowed(self):
        for content in [b'/users/sample.record', b'/api/users/sample.record',
                        base64.b64encode(('sample' + '@' + 'example.org').encode()),
                        ('sample' + '@' + 'example.org').encode('utf-16'),
                        ('file://' + '/h' + 'ome/user/project').encode()]:
            with self.subTest(content=content):
                self.assertEqual(self.scan_bytes(content), 0)


if __name__ == '__main__':
    unittest.main()
