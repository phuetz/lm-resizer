#!/usr/bin/env python3
"""Publication barrier: competitor code and labels must not enter the product."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import sys


def instruction_sections(data):
    """Yield (file offset, size) for machine code in the release formats."""
    if data.startswith(b'\x7fELF\x02\x01'):  # ELF64, little endian
        table, = struct.unpack_from('<Q', data, 40)
        stride, count = struct.unpack_from('<HH', data, 58)
        if stride != 64 or table + count * stride > len(data):
            return
        for i in range(count):
            _, kind, flags, _, offset, size = struct.unpack_from('<IIQQQQ', data, table + i * stride)
            if kind == 1 and flags & 4:  # SHT_PROGBITS, SHF_EXECINSTR
                yield offset, size
    elif data.startswith(b'\xcf\xfa\xed\xfe'):  # Mach-O 64, little endian
        count, length = struct.unpack_from('<II', data, 16)
        pos = 32
        for _ in range(count):
            command, size = struct.unpack_from('<II', data, pos)
            if size < 8 or pos + size > min(len(data), 32 + length):
                raise ValueError('invalid load command')
            if command == 0x19:  # LC_SEGMENT_64
                # __TEXT contains both instructions and real strings (__cstring).
                sections, = struct.unpack_from('<I', data, pos + 64)
                if 72 + 80 * sections > size:
                    raise ValueError('invalid section table')
                for i in range(sections):
                    section = pos + 72 + 80 * i
                    length_bytes, offset = struct.unpack_from('<QI', data, section + 40)
                    flags, = struct.unpack_from('<I', data, section + 64)
                    if flags & 0x80000000:  # S_ATTR_PURE_INSTRUCTIONS
                        yield offset, length_bytes
            pos += size
    elif data.startswith(b'MZ'):  # PE/COFF
        pe, = struct.unpack_from('<I', data, 60)
        if data[pe:pe + 4] != b'PE\0\0':
            return
        count, optional_size = struct.unpack_from('<H12xH', data, pe + 6)
        table = pe + 24 + optional_size
        for i in range(count):
            size, offset, flags = struct.unpack_from('<II12xI', data, table + 40 * i + 16)
            if flags & 0x20:  # IMAGE_SCN_CNT_CODE
                yield offset, size


def printable_strings(data):
    # Keep offsets absolute. Scan everything outside instruction sections,
    # including symbols and trailing data. On unknown or malformed input fall
    # back to the full scan rather than accepting an empty set of strings.
    try:
        sections = sorted((start, size) for start, size in instruction_sections(data) if size)
        end = 1
        for start, size in sections:
            if start < end or start + size > len(data):
                raise ValueError('invalid instruction range')
            end = start + size
    except (struct.error, ValueError):
        sections = []
    printable = re.compile(rb'[\x20-\x7e]{3,}')
    pos = 0
    for start, size in sections:
        yield from printable.finditer(data, pos, start)
        pos = start + size
    yield from printable.finditer(data, pos)


def check(binary):
    binary = str(Path(binary).resolve())
    data = Path(binary).read_bytes()
    # Product labels may have '-' or '_' suffixes; TLS names such as CertKeyShare
    # and certkey must not be mistaken for a product named "rtk".
    forbidden_name = re.compile(rb'(?i)(?<![a-z0-9])(?:rtk|headroom)(?![a-z0-9])')
    found = False
    for run in printable_strings(data):
        printable = run.group()
        for match in forbidden_name.finditer(printable):
            found = True
            offset = run.start() + match.start()
            start = max(0, min(match.start() - 100, len(printable) - 200))
            context = printable[start:start + 200].decode('ascii')
            print(f'offset 0x{offset:x}: matched {match.group().decode("ascii")!r} in {context!r}',
                  file=sys.stderr)
    if found:
        raise AssertionError('forbidden name in published binary strings')
    tree = subprocess.check_output(['cargo', 'tree', '-p', 'lm-resizer', '--locked', '--prefix', 'none'], text=True)
    packages = [line.split()[0].lower() for line in tree.splitlines() if line.split()]
    assert not any(any(name in package for package in packages) for name in ['rtk', 'headroom']), 'forbidden product dependency'
    queue = [()]
    checked = []
    while queue:
        command = queue.pop(0)
        result = subprocess.run([binary, *command, '--help'], capture_output=True, check=True)
        help_text = (result.stdout + result.stderr).decode()
        assert not any(name in help_text.lower() for name in ['rtk', 'headroom']), f'forbidden name in help: {command}'
        checked.append(' '.join(command) or '<root>')
        if 'Commands:\n' in help_text:
            section = help_text.split('Commands:\n', 1)[1].split('\n\n', 1)[0]
            for line in section.splitlines():
                match = re.match(r'^  ([a-z][a-z0-9-]+)\s{2,}', line)
                if match and match[1] != 'help':
                    queue.append((*command, match[1]))
    print(json.dumps(dict(binary_sha256=hashlib.sha256(data).hexdigest(), binary_strings_clean=True, dependency_tree_clean=True,
                          help_commands=checked), indent=2))

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary')
    check(parser.parse_args().binary)
