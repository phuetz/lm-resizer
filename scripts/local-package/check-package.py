#!/usr/bin/env python3
"""Real package acceptance. Python is a test prerequisite, not a user prerequisite."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import time
import zipfile


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--archive', type=Path, required=True)
    p.add_argument('--work', type=Path, required=True)
    args = p.parse_args()
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=False)
    evidence = work / 'evidence'
    evidence.mkdir()
    home = work / 'home'
    home.mkdir()
    state = home / 'state'
    env = dict(os.environ)
    for key in list(env):
        if key.startswith('LM_RESIZER_') or key in ('XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_CONFIG_HOME'):
            del env[key]
    env.update(HOME=str(home), USERPROFILE=str(home), LOCALAPPDATA=str(home / 'Local'),
               APPDATA=str(home / 'AppData'), LM_RESIZER_STATE_DIR=str(state),
               LM_RESIZER_TEE='1', LM_RESIZER_TRACKING='1')
    for name in ['Local', 'AppData']:
        (home / name).mkdir()
    timings = {}
    commands = []

    def run(name, argv, expected=0):
        start = time.perf_counter()
        result = subprocess.run(list(map(str, argv)), env=env, capture_output=True, cwd=work)
        timings[name] = time.perf_counter() - start
        (evidence / (name + '.stdout')).write_bytes(result.stdout)
        (evidence / (name + '.stderr')).write_bytes(result.stderr)
        commands.append({'name': name, 'argv': list(map(str, argv)), 'exit_code': result.returncode,
                         'seconds': timings[name]})
        (evidence / 'commands.json').write_text(json.dumps(commands, indent=2))
        assert (result.returncode == expected if expected is not None else result.returncode != 0), (
            name, result.returncode, result.stdout, result.stderr)
        return result.stdout

    start = time.perf_counter()
    extracted = work / 'extracted'
    with zipfile.ZipFile(args.archive) as z:
        z.extractall(extracted)
    timings['extract'] = time.perf_counter() - start
    windows = os.name == 'nt'
    package = extracted / ('windows-x86_64' if windows else 'linux-x86_64')
    manager = 'manage-windows.ps1' if windows else 'manage-linux.sh'
    host = ([str(Path(os.environ.get('SystemRoot', 'C:/Windows')) / 'System32/WindowsPowerShell/v1.0/powershell.exe'),
             '-NoProfile', '-NonInteractive', '-File'] if windows else ['sh'])
    destination = home / 'LM Resizer essai espace'

    def manage(action, where=package, dest=destination):
        return [*host, where / manager, *(['-Action', action, '-Destination', dest] if windows else [action, dest])]

    run('install', manage('install'))
    binary = destination / ('lm-resizer.exe' if windows else 'lm-resizer')
    producer = work / 'producer.py'
    producer.write_text("import sys\nfrom pathlib import Path\nsys.stdout.buffer.write(Path(sys.argv[1]).read_bytes())\nsys.exit(int(sys.argv[2]))\n")
    raw_success = (json.dumps({'jobs': [{'id': i, 'status': 'success', 'duration': 12,
                                       'details': 'synthetic local acceptance fixture'} for i in range(400)]}, indent=2) + '\n').encode()
    raw_failure = b'INFO: synthetic acceptance case\nERROR: deliberate failure preserved\n'
    total_raw = total_view = 0
    cases = {}
    assert not state.exists(), 'First exec must start without application state'
    for number, (label, raw, code) in enumerate([('success', raw_success, 0), ('failure', raw_failure, 7)], 1):
        fixture = work / (label + '.txt')
        fixture.write_bytes(raw)
        report = json.loads(run(label + '-exec', [binary, 'exec', '--json', '--raw-on-failure', '--',
                                                 sys.executable, producer, fixture, str(code)], code))
        hint = re.fullmatch(r'\[raw: ([a-f0-9]+)\]', report['tee_hint'])
        assert hint, report
        recovered = run(label + '-tee-read', [binary, 'tee', 'read', hint[1]])
        assert recovered == raw, (label, len(recovered), len(raw))
        assert report['exit_code'] == code
        if code:
            assert 'ERROR: deliberate failure preserved' in report['output']
            assert report['filter'] == 'raw_on_failure'
        stats = json.loads(run(label + '-stats', [binary, 'stats', '--json']))['exec_history']
        total_raw += report['original_bytes']
        total_view += report['compressed_bytes']
        assert stats['commands'] == number, stats
        assert stats['original_bytes'] == total_raw and stats['compressed_bytes'] == total_view, stats
        assert stats['bytes_saved'] == total_raw - total_view, stats
        cases[label] = {'exit_code': code, 'tee_id': hint[1], 'recovered_exactly': True,
                        'original_bytes': report['original_bytes'], 'compressed_bytes': report['compressed_bytes'],
                        'stats_commands': stats['commands']}
    assert run('version', [binary, '--version']).strip() == b'lm-resizer 0.2.11'
    original_binary = binary.read_bytes()
    run('refuse-existing', manage('install'), None)
    assert binary.read_bytes() == original_binary
    notice = destination / 'LIRE-MOI.md'
    saved = notice.read_bytes()
    notice.write_bytes(saved + b'\nuser modification\n')
    run('refuse-changed-uninstall', manage('uninstall', destination), None)
    assert binary.exists() and notice.read_bytes() == saved + b'\nuser modification\n'
    notice.write_bytes(saved)
    sentinel = destination / 'personal-note.txt'
    sentinel.write_bytes(b'preserve this user file\n')
    state_before = {str(f.relative_to(state)): hashlib.sha256(f.read_bytes()).hexdigest()
                    for f in state.rglob('*') if f.is_file()}
    run('uninstall-preserve', manage('uninstall', destination))
    assert not binary.exists() and sentinel.read_bytes() == b'preserve this user file\n'
    assert sorted(f.name for f in destination.iterdir()) == ['personal-note.txt']
    assert state_before == {str(f.relative_to(state)): hashlib.sha256(f.read_bytes()).hexdigest()
                            for f in state.rglob('*') if f.is_file()}
    clean = home / 'clean-install'
    run('install-clean', manage('install', dest=clean))
    run('uninstall-clean', manage('uninstall', clean, clean))
    assert not clean.exists()
    # Exercise checksum rejection without touching the delivered archive.
    package_notice = package / 'LIRE-MOI.md'
    package_notice.write_bytes(package_notice.read_bytes() + b'\ncorrupted payload\n')
    refused = home / 'corrupt-install'
    run('refuse-corrupt-package', manage('install', dest=refused), None)
    assert not refused.exists()
    result = {'platform': platform.platform(), 'python': sys.version, 'passed': True,
              'archive_sha256': hashlib.sha256(args.archive.read_bytes()).hexdigest(),
              'binary_sha256': hashlib.sha256(original_binary).hexdigest(), 'cases': cases,
              'timings_seconds': timings, 'cold_scope': 'fresh home and state; OS caches not purged',
              'first_use_extract_install_exec_seconds': timings['extract'] + timings['install'] + timings['success-exec'],
              'uninstall_clean_removed_directory': True, 'uninstall_preserved_user_file_and_state': True}
    (evidence / 'result.json').write_text(json.dumps(result, indent=2))
    with zipfile.ZipFile(work / 'evidence.zip', 'x', zipfile.ZIP_DEFLATED) as z:
        for path in sorted(evidence.iterdir()):
            z.write(path, path.name)
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
