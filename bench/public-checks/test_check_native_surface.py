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


MACH_O_CPUS = {'arm64': (0x0100000c, 0), 'x86_64': (0x01000007, 3)}


def images(code, strings):
    """Minimal section tables for the three 64-bit release formats."""
    for kind in ('ELF', *MACH_O_CPUS, 'PE'):
        header = bytearray(320)
        if kind == 'ELF':
            header[:6] = b'\x7fELF\x02\x01'
            struct.pack_into('<Q', header, 40, 64)  # section table
            struct.pack_into('<HH', header, 58, 64, 3)
            for i, (offset, size, flags) in enumerate([
                    (320, len(code), 6), (320 + len(code), len(strings), 2)], 1):
                struct.pack_into('<IIQQQQ', header, 64 + i * 64, 0, 1, flags, 0, offset, size)
        elif kind in MACH_O_CPUS:
            struct.pack_into('<7I', header, 0, 0xfeedfacf, *MACH_O_CPUS[kind], 2, 1, 232, 0)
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


def signed_mach_o(cpu, *, identifier=b'fixture', strings=b'\0Native CLI\0', symbol=b'_main', slot=0):
    """Make a thin Mach-O with a synthetic CodeDirectory page hash."""
    header = bytearray(384)
    code = b'\x00\x00\x80\x52\xc0\x03\x5f\xd6' if cpu == 'arm64' else b'\x31\xc0\xc3'
    strings_offset = len(header) + len(code)
    symbol_offset = (strings_offset + len(strings) + 15) & ~15
    symbol_entry = struct.pack('<IBBHQ', 1, 0x0f, 1, 0, 0x100000000 + len(header))
    symbol_strings_offset = symbol_offset + len(symbol_entry)
    symbol_strings = b'\0' + symbol + b'\0'
    signature_offset = (symbol_strings_offset + len(symbol_strings) + 15) & ~15
    hash_offset = 88 + len(identifier) + 1
    code_directory = struct.pack(
        '>9I4B48x', 0xfade0c02, hash_offset + 32, 0x20400, 0x2,
        hash_offset, 88, 0, 1, signature_offset, 32, 2, 0, 12,
    ) + identifier + b'\0' + b'\0rtk\0'.ljust(32, b'\0')
    signature = struct.pack('>5I4x', 0xfade0cc0, 24 + len(code_directory), 1, slot, 24) + code_directory
    struct.pack_into('<7I', header, 0, 0xfeedfacf, *MACH_O_CPUS[cpu], 2, 4, 344, 0)
    struct.pack_into('<II16sQQQQIIII', header, 32, 0x19, 232, b'__TEXT',
                     0x100000000, 4096, 0, symbol_offset, 5, 5, 2, 0)
    struct.pack_into('<16s16sQQI12xI', header, 104, b'__text', b'__TEXT',
                     0x100000000 + len(header), len(code), len(header), 0x80000400)
    struct.pack_into('<16s16sQQI12xI', header, 184, b'__cstring', b'__TEXT',
                     0x100000000 + strings_offset, len(strings), strings_offset, 2)
    struct.pack_into('<II16sQQQQIIII', header, 264, 0x19, 72, b'__LINKEDIT',
                     0x100001000, 4096, symbol_offset, signature_offset + len(signature) - symbol_offset,
                     1, 1, 0, 0)
    struct.pack_into('<6I', header, 336, 0x2, 24, symbol_offset, 1, symbol_strings_offset, len(symbol_strings))
    struct.pack_into('<4I', header, 360, 0x1d, 16, signature_offset, len(signature))
    prefix = (header + code + strings).ljust(symbol_offset, b'\0') + symbol_entry + symbol_strings
    return prefix.ljust(signature_offset, b'\0') + signature


def pe_with_exceptions(entries, *, strings=b'\0Native CLI\0', padding=b'', directory=None, machine=0x8664):
    """Make an x64 executable whose exception table holds the given address triplets."""
    code = b'\x31\xc0\xc3'
    table = b''.join(struct.pack('<3I', *entry) for entry in entries) + padding
    header = bytearray(88 + 240 + 3 * 40)
    header[:2] = b'MZ'
    struct.pack_into('<I', header, 60, 64)
    struct.pack_into('<4sHH12xH', header, 64, b'PE\0\0', machine, 3, 240)
    struct.pack_into('<H', header, 88, 0x20b)
    struct.pack_into('<I', header, 88 + 108, 16)
    struct.pack_into('<II', header, 88 + 136, *(directory or (0x900000, 12 * len(entries))))
    offset = len(header)
    for i, (name, address, length, content, flags) in enumerate([
            (b'.text', 0x1000, 0x500000, code, 0x60000020),
            (b'.rdata', 0x600000, 0x1000, strings, 0x40000040),
            (b'.pdata', 0x900000, len(table), table, 0x40000040)]):
        struct.pack_into('<8s4I12xI', header, 88 + 240 + i * 40, name, length, address, len(content), offset, flags)
        offset += len(content)
    return bytes(header) + code + strings + table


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

    def test_mach_o_page_hash_bytes_are_not_labels(self):
        for cpu in MACH_O_CPUS:
            with self.subTest(cpu=cpu):
                self.run_check(signed_mach_o(cpu))

    def test_mach_o_real_strings_in_a_signed_binary_are_rejected(self):
        for cpu in MACH_O_CPUS:
            for arguments in ({'identifier': b'rtk'}, {'strings': b'\0rtk\0'}, {'symbol': b'_rtk'}):
                image = signed_mach_o(cpu, **arguments)
                stderr = io.StringIO()
                with self.subTest(cpu=cpu, arguments=arguments), contextlib.redirect_stderr(stderr):
                    with self.assertRaisesRegex(AssertionError, 'forbidden name in published binary strings'):
                        self.run_check(image)
                    offset = image.index(b'rtk')
                    self.assertIn(f'offset 0x{offset:x}:', stderr.getvalue())
                    self.assertNotIn(f'offset 0x{image.rindex(b"rtk"):x}:', stderr.getvalue())

    def test_mach_o_invalid_signature_cannot_hide_a_label(self):
        for cpu in MACH_O_CPUS:
            overlapping = signed_mach_o(cpu)
            struct.pack_into('<I', overlapping, 352, overlapping.index(b'rtk'))
            for case, image in [('unexpected slot', signed_mach_o(cpu, slot=1)),
                                ('truncated file', signed_mach_o(cpu)[:-1]),
                                ('overlapping string table', overlapping)]:
                with self.subTest(cpu=cpu, case=case), contextlib.redirect_stderr(io.StringIO()):
                    with self.assertRaisesRegex(AssertionError, 'forbidden name in published binary strings'):
                        self.run_check(image)

    # The bytes of address 0x4b7472 read "rtK". The first Windows build of 0.2.11
    # was refused for three such bytes in its exception table.
    FUNCTION = (0x1000, 0x4b7472, 0x600000)

    def test_windows_exception_addresses_are_not_labels(self):
        image = pe_with_exceptions([self.FUNCTION, (0x4b7480, 0x4b7490, 0x600000)])
        self.assertIn(b'\0rtK\0', image)
        self.run_check(image)

    def test_windows_exception_table_cannot_hide_a_label(self):
        label = struct.unpack('<I', b'\0rtk')[0]
        for case, image in [
                ('string beside the table', pe_with_exceptions([(0x1000, 0x1010, 0x600000)], strings=b'\0rtK\0')),
                ('bytes after the table', pe_with_exceptions([(0x1000, 0x1010, 0x600000)], padding=b'\0rtK\0')),
                ('entry outside the code', pe_with_exceptions([(0x1000, label, 0x600000)])),
                ('functions out of order', pe_with_exceptions([self.FUNCTION, (0x1000, 0x1010, 0x600000)])),
                ('incomplete entry', pe_with_exceptions([self.FUNCTION], directory=(0x900000, 11))),
                ('directory outside the file', pe_with_exceptions([self.FUNCTION], directory=(0x900000, 24))),
                ('another processor', pe_with_exceptions([self.FUNCTION], machine=0xaa64))]:
            stderr = io.StringIO()
            with self.subTest(case=case), contextlib.redirect_stderr(stderr):
                with self.assertRaisesRegex(AssertionError, 'forbidden name in published binary strings'):
                    self.run_check(image)
                self.assertIn(f'offset 0x{image.lower().index(b"rtk"):x}:', stderr.getvalue())

if __name__ == '__main__':
    unittest.main()
