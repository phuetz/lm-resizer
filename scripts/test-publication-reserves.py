#!/usr/bin/env python3
"""Regressions for release privacy, archive metadata and notice review."""
import importlib.util
import io
from pathlib import Path
import subprocess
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


if __name__ == '__main__':
    unittest.main()
