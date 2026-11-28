#!/usr/bin/env python3
"""The publication barrier must work without a platform-specific strings tool."""
import contextlib
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import check_native_surface


class NativeSurface(unittest.TestCase):
    def run_check(self, payload):
        def output(args, **kwargs):
            if args[0] != 'cargo':
                raise FileNotFoundError(args[0])
            return 'lm-resizer v0.2.7\n'

        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / 'candidate.exe'
            binary.write_bytes(payload)
            help_result = subprocess.CompletedProcess([], 0, b'Native CLI\n', b'')
            with mock.patch.object(subprocess, 'check_output', side_effect=output), \
                    mock.patch.object(subprocess, 'run', return_value=help_result), \
                    contextlib.redirect_stdout(io.StringIO()):
                check_native_surface.check(binary)

    def test_check_runs_without_a_strings_tool(self):
        # Printable fragments separated by binary bytes must remain separate.
        self.run_check(b'\x00Native CLI\x00he\x00adroom\x00')

    def test_forbidden_binary_labels_are_still_rejected(self):
        for label in [b'RTK', b'Headroom', b'rtk-core', b'HEADROOM_python']:
            with self.subTest(label=label):
                with self.assertRaisesRegex(AssertionError, 'forbidden name in published binary strings'):
                    self.run_check(b'\x00published ' + label + b' label\x00')

    def test_tls_symbols_are_not_product_labels(self):
        self.run_check(b'\x00CertifiedKeycertkeyocspRsaSigner\x00SignatureAlgorithmsCertKeyShare\x00')


if __name__ == '__main__':
    unittest.main()
