#!/usr/bin/env python3
"""Create a local source export and unrelated one-commit root under _qa only."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile

ROOT = Path(__file__).resolve().parents[1]

def git(folder, *args, env=None):
    return subprocess.check_output(['git', '-C', str(folder), *args], env=env)

def prepare(output):
    if not output.is_relative_to(ROOT / '_qa') or output == ROOT / '_qa':
        raise ValueError('output must be a new directory inside this checkout’s _qa')
    if output.exists():
        raise ValueError('output already exists; never overwrite a prepared root')
    if git(ROOT, 'status', '--porcelain').strip():
        raise ValueError('commit the reviewed source tree before preparing its root')
    source_head = git(ROOT, 'rev-parse', 'HEAD').decode().strip()
    source_tree = git(ROOT, 'rev-parse', 'HEAD^{tree}').decode().strip()
    output.mkdir(parents=True)
    export = output / 'export'
    export.mkdir()
    archive = git(ROOT, 'archive', source_head)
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
    args = parser.parse_args()
    try:
        prepare(args.output.resolve())
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f'FAIL: {exc}\n')
