import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

root = Path.cwd()
qa = root / '.flotte/qa'
proof = root / '.flotte/preuves'
proof.mkdir(exist_ok=True)
binary = qa / 'bin/lm-resizer.exe'
results = []

def sha(data):
    return hashlib.sha256(data).hexdigest()

def invoke(shell, args):
    if shell == 'pwsh':
        quote = lambda s: "'" + str(s).replace("'", "''") + "'"
        command = '& ' + ' '.join(quote(s) for s in args) + '; exit $LASTEXITCODE'
        argv = ['pwsh', '-NoProfile', '-NonInteractive', '-Command', command]
    else:
        command = subprocess.list2cmdline([str(a) for a in args])
        batch = qa / 'client-command.cmd'
        batch.write_text('@echo off\nchcp 65001 >nul\n' + command + '\nexit /b %errorlevel%\n', encoding='utf-8')
        argv = ['cmd.exe', '/d', '/c', str(batch)]
    start = time.perf_counter()
    p = subprocess.run(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=root)
    return p, round((time.perf_counter()-start)*1000, 2), argv

emitter = qa / 'emit.py'
emitter.write_text('import pathlib,sys\nsys.stdout.buffer.write(pathlib.Path(sys.argv[1]).read_bytes())\nsys.stdout.buffer.flush()\nsys.exit(int(sys.argv[2]))\n', encoding='utf-8')
tree = qa / 'arbre été'
for d in range(12):
    folder = tree / f'dossier-{d:02d}'
    folder.mkdir(parents=True, exist_ok=True)
    for n in range(70):
        (folder / f'fichier-{n:03d}.txt').touch()
utf8 = ''.join(f'INFO événement {i:04d} résumé été cœur\r\n' for i in range(600)).encode('utf-8')
utf16 = b'\xff\xfe' + (''.join(f'INFO événement {i:04d}\r\n' for i in range(300)) + 'ERROR erreur utile été résumé\r\n').encode('utf-16-le')
failure = 'ERROR premier client : échec prévu été\r\n'.encode('utf-8')
for name, data in [('utf8', utf8), ('utf16', utf16), ('failure', failure)]:
    (qa / f'{name}.bin').write_bytes(data)

cases = [
    ('git-log', ['git', 'log', '-100'], 0, None),
    ('dir-s', ['cmd.exe', '/d', '/c', 'dir', '/s', '/b', str(tree)], 0, None),
    ('failure', [sys.executable, str(emitter), str(qa/'failure.bin'), '37'], 37, failure),
    ('accents-utf8', [sys.executable, str(emitter), str(qa/'utf8.bin'), '0'], 0, utf8),
    ('utf16', [sys.executable, str(emitter), str(qa/'utf16.bin'), '23'], 23, utf16),
    ('json-demo', [sys.executable, str(emitter), str(root/'fixtures/json-synthetic/json-jobs.txt'), '0'], 0, (root/'fixtures/json-synthetic/json-jobs.txt').read_bytes()),
    ('cargo-test', ['cargo', 'test', '--workspace', '--release', '--locked', '--offline', '--no-fail-fast'], 0, None),
]
if '--quick' in sys.argv:
    cases = [c for c in cases if c[0] != 'cargo-test']

for shell in ['pwsh', 'cmd']:
    for name, args, expected_code, known_raw in cases:
        print(f'START {shell} {name}', flush=True)
        baseline = None
        if name in ['git-log', 'dir-s']:
            baseline, direct_ms, direct_argv = invoke(shell, args)
            known_raw = baseline.stdout
            assert baseline.returncode == 0, baseline.stderr
        p, elapsed, argv = invoke(shell, ['lm-resizer', 'exec', '--json', '--', *args])
        (proof/f'{shell}-{name}.json').write_bytes(p.stdout)
        (proof/f'{shell}-{name}.stderr').write_bytes(p.stderr)
        try:
            report = json.loads(p.stdout)
            assert p.returncode == expected_code, (p.returncode, expected_code, p.stderr)
            assert report['exit_code'] == expected_code, report
            hint = report.get('tee_hint')
            key = re.search(r'[0-9a-f]{12}', hint).group(0) if hint else None
            if key:
                recovered, recover_ms, recover_argv = invoke(shell, ['lm-resizer', 'tee', 'read', key])
                assert recovered.returncode == 0, recovered.stderr
                data = recovered.stdout
                (proof/f'{shell}-{name}.recovered.bin').write_bytes(data)
                archived = next((qa/'state').rglob(f'{key}*.log')).read_bytes()
                assert data == archived, 'tee differs from archived capture'
                if known_raw is not None:
                    assert data == known_raw, (len(data), len(known_raw), 'tee differs from producer')
                assert len(data) == report['original_bytes'], report
            else:
                data = report['output'].encode('utf-8')
                assert known_raw is not None and data == known_raw, 'missing recoverable original'
                recover_ms = None
            if name == 'utf16':
                assert 'ERROR erreur utile été résumé' in report['output'], report
            if name == 'failure':
                assert 'échec prévu été' in report['output'], report
            if name == 'json-demo':
                assert report['compressed_bytes'] < report['original_bytes'], report
            test_counts = [dict(zip(['passed','failed','ignored','measured','filtered'], map(int, m))) for m in re.findall(r'test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out', data.decode('utf-8', errors='replace'))]
            item = dict(shell=shell, case=name, command=argv, exit=p.returncode, original_bytes=report['original_bytes'], compressed_bytes=report['compressed_bytes'], duration_ms=elapsed, tee=key, recovery_ms=recover_ms, original_sha256=sha(known_raw) if known_raw is not None else sha(archived), recovered_sha256=sha(data), comparison='independent producer' if known_raw is not None else 'execution archive', test_counts=test_counts, result='PASS')
        except Exception as e:
            item = dict(shell=shell, case=name, command=argv, exit=p.returncode, duration_ms=elapsed, result='FAIL', error=repr(e))
        results.append(item)
        (proof/'first-client.json').write_text(json.dumps(results, indent=2, ensure_ascii=False), encoding='utf-8')
        print(json.dumps({k:v for k,v in item.items() if k not in ['command','test_counts']}, ensure_ascii=False), flush=True)
        if item['result'] != 'PASS':
            print(p.stdout[:1600].decode('utf-8',errors='replace'), flush=True)
            sys.exit(1)
sys.exit(0)
