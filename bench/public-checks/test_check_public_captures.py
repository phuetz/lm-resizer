#!/usr/bin/env python3
"""An archive is checked without Git; private content must still be rejected."""
import gzip
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("check_public_captures.py")


class FrozenEvidence(unittest.TestCase):
    def test_historical_hashes(self):
        folder = Path(__file__).resolve().parents[1] / 'rtk-parity'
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


class WithoutGit(unittest.TestCase):
    def test_archive_is_checked_without_git(self):
        with tempfile.TemporaryDirectory() as root:
            # ROOT = parents[2] du script : bench/public-checks/ sous un dossier sans .git.
            real = Path(root) / "bench" / "public-checks"
            real.mkdir(parents=True)
            shutil.copy(SCRIPT, real / SCRIPT.name)
            done = subprocess.run(
                [sys.executable, "-I", str(real / SCRIPT.name)], capture_output=True, text=True
            )
        self.assertEqual(done.returncode, 0)
        self.assertNotIn("Traceback", done.stderr)
        self.assertIn("no private identifiers", done.stdout)

    def test_authorized_copyright_is_preserved(self):
        with tempfile.TemporaryDirectory() as root:
            scripts = Path(root) / "bench" / "public-checks"
            scripts.mkdir(parents=True)
            shutil.copy(SCRIPT, scripts / SCRIPT.name)
            (Path(root) / "LICENSE").write_text("Copyright (c) 2026 " + "Pat" + "rice H" + "uetz / Ag" + "ile Up")
            done = subprocess.run([sys.executable, "-I", str(scripts / SCRIPT.name)], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_private_first_name_still_fails(self):
        with tempfile.TemporaryDirectory() as root:
            scripts = Path(root) / "bench" / "public-checks"
            scripts.mkdir(parents=True)
            shutil.copy(SCRIPT, scripts / SCRIPT.name)
            (Path(root) / "fixture.txt").write_text("customer: " + "Pat" + "rice")
            done = subprocess.run([sys.executable, "-I", str(scripts / SCRIPT.name)], capture_output=True, text=True)
        self.assertNotEqual(done.returncode, 0)

    def test_compressed_corpus_rejects_private_identity(self):
        with tempfile.TemporaryDirectory() as root:
            scripts = Path(root) / "bench" / "public-checks"
            scripts.mkdir(parents=True)
            shutil.copy(SCRIPT, scripts / SCRIPT.name)
            corpus = Path(root) / "corpus.json.gz"
            corpus.write_bytes(gzip.compress(("p" + "hu" + "etz").encode()))
            done = subprocess.run(
                [sys.executable, "-I", str(scripts / SCRIPT.name)], capture_output=True, text=True
            )
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("corpus.json.gz", done.stderr)


if __name__ == "__main__":
    unittest.main()
