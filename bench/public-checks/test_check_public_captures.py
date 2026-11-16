#!/usr/bin/env python3
"""An archive is checked without Git; private content must still be rejected."""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("check_public_captures.py")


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

    def test_compressed_corpus_rejects_private_identity(self):
        import gzip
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
