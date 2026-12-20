#!/usr/bin/env python3
"""The publication barrier must work without a platform-specific strings tool."""
import contextlib
import io
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest import mock

import check_native_surface


def images(code, strings):
    """Minimal section tables for the three 64-bit release formats."""
    for kind in ('ELF', 'Mach-O', 'PE'):
        header = bytearray(320)
        if kind == 'ELF':
            header[:6] = b'\x7fELF\x02\x01'
            struct.pack_into('<Q', header, 40, 64)  # section table
            struct.pack_into('<HH', header, 58, 64, 3)
            for i, (offset, size, flags) in enumerate([
                    (320, len(code), 6), (320 + len(code), len(strings), 2)], 1):
                struct.pack_into('<IIQQQQ', header, 64 + i * 64, 0, 1, flags, 0, offset, size)
        elif kind == 'Mach-O':
            struct.pack_into('<I12xII', header, 0, 0xfeedfacf, 1, 232)
            struct.pack_into('<II16s', header, 32, 0x19, 232, b'__TEXT')
            struct.pack_into('<I', header, 32 + 64, 2)
            for i, (name, offset, size, flags) in enumerate([
                    (b'__text', 320, len(code), 0x80000400),
                    (b'__cstring', 320 + len(code), len(strings), 2)]):
                struct.pack_into('<16s16sQQI12xI', header, 104 + i * 80,
                                 name, b'__TEXT', 0, size, offset, flags)
        else:
            header[:2] = b'MZ'
            struct.pack_into('<I', header, 60, 64)
            struct.pack_into('<4sHH', header, 64, b'PE\0\0', 0x8664, 2)
            for i, (name, offset, size, flags) in enumerate([
                    (b'.text', 320, len(code), 0x60000020),
                    (b'.rdata', 320 + len(code), len(strings), 0x40000040)]):
                struct.pack_into('<8s8xII12xI', header, 88 + i * 40, name, size, offset, flags)
        yield kind, header + code + strings


class NativeSurface(unittest.TestCase):
    def run_check(self, payload, tree='lm-resizer v0.2.9\n', help_text=b'Native CLI\n'):
        def output(args, **kwargs):
            if args[0] != 'cargo':
                raise FileNotFoundError(args[0])
            return tree

        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / 'candidate.exe'
            binary.write_bytes(payload)
            help_result = subprocess.CompletedProcess([], 0, help_text, b'')
            with mock.patch.object(subprocess, 'check_output', side_effect=output), \
                    mock.patch.object(subprocess, 'run', return_value=help_result), \
                    contextlib.redirect_stdout(io.StringIO()):
                check_native_surface.check(binary)

    def test_check_runs_without_a_strings_tool(self):
        # Printable fragments separated by binary bytes must remain separate.
        self.run_check(b'\x00Native CLI\x00he\x00adroom\x00')

    def test_forbidden_binary_labels_are_still_rejected(self):
        for label in [b'RTK', b'Headroom', b'rtk-core', b'HEADROOM_python']:
            with self.subTest(label=label), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaisesRegex(AssertionError, 'forbidden name in published binary strings'):
                    self.run_check(b'\x00published ' + label + b' label\x00')

    def test_tls_symbols_are_not_product_labels(self):
        self.run_check(b'\x00CertifiedKeycertkeyocspRsaSigner\x00SignatureAlgorithmsCertKeyShare\x00')

    def test_dependency_and_help_checks_are_independent(self):
        with self.assertRaisesRegex(AssertionError, 'forbidden product dependency'):
            self.run_check(b'Native CLI', tree='rtk-core v1\n')
        with self.assertRaisesRegex(AssertionError, 'forbidden name in help'):
            self.run_check(b'Native CLI', help_text=b'Headroom\n')

    def test_instruction_bytes_are_not_labels(self):
        code = b"\0:rtk\0RTK'\0Rtk)\0"
        for kind, image in images(code, b'\0Native CLI\0'):
            with self.subTest(kind=kind):
                self.run_check(image)

    def test_even_short_labels_in_data_are_rejected_at_the_file_offset(self):
        for label in (b'RTK', b':rtk', b'rtk-core', b'HEADROOM_python'):
            for kind, image in images(b'\x90' * 8, b'\0' + label + b'\0'):
                with self.subTest(kind=kind, label=label):
                    stderr = io.StringIO()
                    with contextlib.redirect_stderr(stderr), self.assertRaisesRegex(
                            AssertionError, 'forbidden name in published binary strings'):
                        self.run_check(image)
                    offset = 329 + int(label.startswith(b':'))
                    self.assertIn(f'offset 0x{offset:x}:', stderr.getvalue())

    def test_truncated_headers_cannot_hide_a_label(self):
        for magic in (b'\x7fELF\x02\x01', b'\xcf\xfa\xed\xfe', b'MZ'):
            with self.subTest(magic=magic), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaisesRegex(AssertionError, 'forbidden name in published binary strings'):
                    self.run_check(magic + b'\0rtk-core\0')


if __name__ == '__main__':
    unittest.main()
