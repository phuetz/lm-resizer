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
            # ROOT = parents[2] du script : bench/real/ sous un dossier sans .git.
            real = Path(root) / "bench" / "real"
            real.mkdir(parents=True)
            shutil.copy(SCRIPT, real / SCRIPT.name)
            done = subprocess.run(
                [sys.executable, "-I", str(real / SCRIPT.name)], capture_output=True, text=True
            )
        self.assertEqual(done.returncode, 0)
        self.assertNotIn("Traceback", done.stderr)
        self.assertIn("no private identifiers", done.stdout)


if __name__ == "__main__":
    unittest.main()
