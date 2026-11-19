#!/usr/bin/env python3
"""Create a local source export and unrelated one-commit root under _qa only."""
import argparse
import hashlib
import io
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile

ROOT = Path(__file__).resolve().parents[1]

def git(folder, *args, env=None):
    return subprocess.check_output(['git', '-C', str(folder), *args], env=env)

def check_python_surface(archive):
    """Fail before export if the archived Rust test does not name every Python file.

    Read the actual archived revision, never the working tree or a generated
    list of exceptions. Unknown Rust test syntax fails closed.
    """
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        members = tar.getmembers()
        if any(not (member.isfile() or member.isdir()) for member in members):
            raise ValueError('only ordinary source files and directories may be exported')
        try:
            source = tar.extractfile('src/main.rs').read().decode('utf-8')
        except (KeyError, AttributeError, UnicodeError) as exc:
            raise ValueError('cannot read exact Python exceptions from src/main.rs') from exc
        start = source.find('fn repository_has_no_python_runtime_surface()')
        # Delimit this test's exception array, not strings elsewhere in the file.
        contract = source[start:] if start >= 0 else ''
        contract = contract.split('\n    #[test]', 1)[0]
        contract = re.sub(r'^\s*//[^\n]*$', '', contract, flags=re.MULTILINE)
        matches = re.findall(
            r'if\s*\[\s*((?:"[^"\n]+"\s*,?\s*)+)\]\s*'
            r'\.iter\(\)\s*\.any\(\|relative\| path == root\.join\(relative\)\)',
            contract)
        if len(matches) != 1:
            raise ValueError('cannot read exact Python exceptions from runtime-surface test')
        allowed = set(re.findall(r'"([^"\n]+)"', matches[0]))
        forbidden_names = {'pyproject.toml', 'requirements.txt', 'setup.py', 'Pipfile', 'poetry.lock'}
        forbidden = sorted(member.name for member in members if member.isfile()
                           and member.name not in allowed
                           and (member.name.endswith('.py') or Path(member.name).name in forbidden_names))
        if forbidden:
            raise ValueError(f'unapproved Python surface in export: {forbidden}')


def repair_packaging_exceptions(public):
    """Restore the two offline packaging exceptions missing from a legacy assembly.

    Never infer exceptions from files on disk: an unexpected Python file must
    still fail the Rust runtime-surface test.
    """
    path = public / 'src/main.rs'
    source = path.read_text()
    start = source.index('fn repository_has_no_python_runtime_surface()')
    anchor = '                "scripts/check-doc-links.py",\n'
    offset = source.index(anchor, start) + len(anchor)
    additions = ''
    for name in ('scripts/package-local.py', 'scripts/local-package/check-package.py'):
        line = f'                "{name}",\n'
        if (public / name).is_file() and line not in source[start:]:
            additions += line
    if additions:
        path.write_text(source[:offset] + additions + source[offset:])


def repair_public(source, revision, output):
    """Export a reviewed public revision without importing private source data."""
    if output.exists():
        raise ValueError('output already exists; never overwrite a prepared tree')
    head = git(source, 'rev-parse', '--verify', revision + '^{commit}').decode().strip()
    archive = git(source, 'archive', head)
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        if any(not (member.isfile() or member.isdir()) for member in tar.getmembers()):
            raise ValueError('only ordinary source files and directories may be exported')
        output.mkdir(parents=True)
        tar.extractall(output, filter='data')
    repair_packaging_exceptions(output)
    print(json.dumps({'public_base': head, 'archive_sha256': hashlib.sha256(archive).hexdigest()}))


def prepare(output):
    if not output.is_relative_to(ROOT / '_qa') or output == ROOT / '_qa':
        raise ValueError('output must be a new directory inside this checkout’s _qa')
    if output.exists():
        raise ValueError('output already exists; never overwrite a prepared root')
    if git(ROOT, 'status', '--porcelain').strip():
        raise ValueError('commit the reviewed source tree before preparing its root')
    source_head = git(ROOT, 'rev-parse', 'HEAD').decode().strip()
    source_tree = git(ROOT, 'rev-parse', 'HEAD^{tree}').decode().strip()
    archive = git(ROOT, 'archive', source_head)
    check_python_surface(archive)
    output.mkdir(parents=True)
    export = output / 'export'
    export.mkdir()
    (output / 'source.tar').write_bytes(archive)
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        if any(not (member.isfile() or member.isdir()) for member in tar.getmembers()):
            raise ValueError('only ordinary source files and directories may be exported')
        tar.extractall(export, filter='data')
    # Refuse the exported bytes before copying or initializing any public Git root.
    guard = subprocess.run([sys.executable, str(ROOT / 'scripts/check-public-tree.py'), str(export)],
                           capture_output=True)
    (output / 'privacy-check.json').write_bytes(guard.stdout)
    if guard.returncode:
        raise ValueError(f'public-tree privacy gate refused export (exit {guard.returncode}); see privacy-check.json')
    public = output / 'racine'
    shutil.copytree(export, public)
    env = dict(os.environ)
    for key in list(env):
        if key.startswith('GIT_'):
            del env[key]
    env.update(GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull,
               GIT_AUTHOR_NAME='LM Resizer contributors', GIT_AUTHOR_EMAIL='contributors@example.invalid',
               GIT_COMMITTER_NAME='LM Resizer contributors', GIT_COMMITTER_EMAIL='contributors@example.invalid')
    date = git(ROOT, 'show', '-s', '--format=%cI', source_head).decode().strip()
    env.update(GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
    git(public, 'init', '--quiet', '--template=', '--initial-branch=main', env=env)
    paths = [p for p in git(ROOT, 'ls-tree', '-r', '--name-only', '-z', source_head).decode().split('\0') if p]
    for name in paths:
        git(public, '-c', 'core.autocrlf=false', 'add', '--', name, env=env)
    git(public, '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=' + os.devnull,
        'commit', '--quiet', '-m', 'Racine publique initiale assainie', env=env)
    head = git(public, 'rev-parse', 'HEAD', env=env).decode().strip()
    tree = git(public, 'rev-parse', 'HEAD^{tree}', env=env).decode().strip()
    if tree != source_tree:
        raise ValueError('public tree differs from reviewed source tree')
    assert git(public, 'rev-list', '--count', '--all', env=env).strip() == b'1'
    assert git(public, 'for-each-ref', '--format=%(refname)', env=env).strip() == b'refs/heads/main'
    assert git(public, 'rev-list', '--parents', 'HEAD', env=env).strip() == head.encode()
    assert not git(public, 'remote', env=env).strip()
    assert not git(public, 'status', '--porcelain', env=env).strip()
    inventory = git(public, 'cat-file', '--batch-all-objects', '--batch-check=%(objectname) %(objecttype) %(objectsize)', env=env)
    (output / 'objects.txt').write_bytes(inventory)
    all_objects = {line.split()[0] for line in inventory.splitlines()}
    reachable = {line.split()[0] for line in git(public, 'rev-list', '--objects', '--all', env=env).splitlines()}
    assert all_objects == reachable, 'unreachable or foreign objects present'
    assert not (public / '.git/objects/info/alternates').exists()
    fsck = subprocess.run(['git', '-C', str(public), 'fsck', '--full', '--no-reflogs', '--unreachable'],
                          env=env, capture_output=True, check=True)
    (output / 'fsck.txt').write_bytes(fsck.stdout + fsck.stderr)
    # Dump the commit and every tree object for a decoded metadata scan. Every
    # blob is already represented byte-for-byte in the sole exported tree.
    metadata = output / 'git-metadata'
    metadata.mkdir()
    for line in inventory.decode().splitlines():
        oid, kind, _ = line.split()
        if kind != 'blob':
            (metadata / (oid + '.' + kind)).write_bytes(git(public, 'cat-file', kind, oid, env=env))
    proof = {'source_head':source_head, 'source_tree':source_tree, 'public_head':head,
             'public_tree':tree, 'files':len(paths), 'commits':1, 'refs':['refs/heads/main'],
             'remotes':[], 'objects':len(all_objects), 'all_objects_reachable':True,
             'archive_sha256':hashlib.sha256(archive).hexdigest(),
             'object_inventory_sha256':hashlib.sha256(inventory).hexdigest()}
    (output / 'inventory.json').write_text(json.dumps(proof, indent=2) + '\n')
    print(json.dumps(proof, indent=2))

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / '_qa/pret-public')
    parser.add_argument('--repair-public-from', type=Path, help='read-only reviewed public repository')
    parser.add_argument('--revision', default='HEAD', help='public revision to export and repair')
    args = parser.parse_args()
    try:
        if args.repair_public_from:
            repair_public(args.repair_public_from.resolve(), args.revision, args.output.resolve())
        else:
            prepare(args.output.resolve())
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f'FAIL: {exc}\n')
