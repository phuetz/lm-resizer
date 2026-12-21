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


def mach_o_page_hashes(data, offset, size):
    """Yield the page hash range of a linker's ad hoc signature."""
    if size < 20:
        return
    magic, length, count, slot, directory = struct.unpack_from('>5I', data, offset)
    if (magic != 0xfade0cc0 or count != 1 or slot != 0  # Embedded signature, primary CodeDirectory
            or not 20 <= directory <= length - 44 <= size - 44):
        return
    start = offset + directory
    (magic, directory_size, version, flags, hash_offset, identifier,
     special_slots, pages, code_limit, hash_size, hash_type, _, page_shift) = struct.unpack_from('>9I4B', data, start)
    if (magic != 0xfade0c02 or version < 0x20001 or not flags & 0x2  # CS_ADHOC
            or special_slots or code_limit != offset or not 0 < page_shift <= 16
            or (hash_size, hash_type) != (32, 2)):  # SHA-256
        return
    page_size = 1 << page_shift
    if (pages != (code_limit + page_size - 1) // page_size
            or not 44 <= identifier < hash_offset
            or hash_offset + pages * hash_size != directory_size
            or directory + directory_size > length
            or data.find(b'\0', start + identifier, start + hash_offset) < 0):
        return
    yield start + hash_offset, pages * hash_size


def mach_o_non_string_ranges(data):
    count, length = struct.unpack_from('<II', data, 16)
    commands_end = 32 + length
    if commands_end > len(data):
        raise ValueError('invalid load command table')
    pos = 32
    data_end = commands_end
    linkedit = None
    signature = None
    for _ in range(count):
        if pos + 8 > commands_end:
            raise ValueError('truncated load command')
        command, size = struct.unpack_from('<II', data, pos)
        if size < 8 or size % 8 or pos + size > commands_end:
            raise ValueError('invalid load command')
        if command == 0x19:  # LC_SEGMENT_64
            if size < 72:
                raise ValueError('truncated segment')
            name, file_offset, file_size, sections = struct.unpack_from('<16s16xQQ8xI', data, pos + 8)
            if 72 + 80 * sections > size:
                raise ValueError('invalid section table')
            if name.rstrip(b'\0') == b'__LINKEDIT':
                if linkedit is not None:
                    raise ValueError('duplicate __LINKEDIT segment')
                linkedit = file_offset, file_offset + file_size
            elif file_size:
                data_end = max(data_end, file_offset + file_size)
            for i in range(sections):
                section = pos + 72 + 80 * i
                length_bytes, offset = struct.unpack_from('<QI', data, section + 40)
                flags, = struct.unpack_from('<I', data, section + 64)
                # __TEXT contains both instructions and real strings (__cstring).
                if flags & 0x80000000:  # S_ATTR_PURE_INSTRUCTIONS
                    yield offset, length_bytes
        elif command == 0x2:  # LC_SYMTAB
            if size != 24:
                raise ValueError('invalid symbol table command')
            symbols, count_symbols, strings, string_size = struct.unpack_from('<4I', data, pos + 8)
            data_end = max(data_end, symbols + count_symbols * 16, strings + string_size)
        elif command == 0x1d:  # LC_CODE_SIGNATURE
            if size != 16 or signature is not None:
                raise ValueError('invalid code signature command')
            signature = struct.unpack_from('<II', data, pos + 8)
        pos += size
    if pos != commands_end:
        raise ValueError('invalid load command table size')
    if linkedit is not None and signature is not None:
        offset, size = signature
        start, end = linkedit
        if max(data_end, start) <= offset and offset + size == end <= len(data):
            yield from mach_o_page_hashes(data, offset, size)


def pe_exception_table(data, pe, optional_size, sections):
    """Yield the x64 exception table: triplets of 32-bit addresses, never text."""
    machine, = struct.unpack_from('<H', data, pe + 4)
    optional = pe + 24
    if machine != 0x8664 or optional_size < 144:  # Up to the fourth data directory
        return
    magic, = struct.unpack_from('<H', data, optional)
    directories, = struct.unpack_from('<I', data, optional + 108)
    if magic != 0x20b or directories < 4:  # PE32+
        return
    address, size = struct.unpack_from('<II', data, optional + 136)
    if not size:
        return
    code = [(start, start + length) for start, length, _, _, flags in sections if flags & 0x20]
    holders = [offset + address - start for start, _, offset, raw, flags in sections
               if start <= address and address + size <= start + raw and not flags & 0x20]
    if size % 12 or len(holders) != 1 or holders[0] + size > len(data):
        raise ValueError('invalid exception directory')
    # Accept the range only if every entry is what the loader expects: functions
    # in increasing order, inside the code. A label cannot satisfy that by itself.
    previous = 0
    for begin, end, _ in struct.iter_unpack('<3I', data[holders[0]:holders[0] + size]):
        if not previous <= begin < end or not any(low <= begin and end <= high for low, high in code):
            raise ValueError('invalid exception entry')
        previous = end
    yield holders[0], size


def non_string_ranges(data):
    """Yield (file offset, size) for known non-string bytes in the release formats."""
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
        yield from mach_o_non_string_ranges(data)
    elif data.startswith(b'MZ'):  # PE/COFF
        pe, = struct.unpack_from('<I', data, 60)
        if data[pe:pe + 4] != b'PE\0\0':
            return
        count, optional_size = struct.unpack_from('<H12xH', data, pe + 6)
        table = pe + 24 + optional_size
        sections = []
        for i in range(count):
            length, address, size, offset, flags = struct.unpack_from('<4I12xI', data, table + 40 * i + 8)
            sections.append((address, length, offset, size, flags))
            if flags & 0x20:  # IMAGE_SCN_CNT_CODE
                yield offset, size
        yield from pe_exception_table(data, pe, optional_size, sections)


def printable_strings(data):
    # Keep offsets absolute. Scan everything outside the known binary ranges,
    # including symbols and trailing data. On unknown or malformed input fall
    # back to the full scan rather than accepting an empty set of strings.
    try:
        sections = sorted((start, size) for start, size in non_string_ranges(data) if size)
        end = 1
        for start, size in sections:
            if start < end or start + size > len(data):
                raise ValueError('invalid non-string range')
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
