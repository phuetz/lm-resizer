#!/usr/bin/env python3
"""Rejeu synthétique : python3 bench/public-checks/replay-failures.py /chemin/lm-resizer."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ERRORS = {
    37: 'ERROR: synthetic service alpha failed to start',
    249: 'thread worker panicked at synthetic.rs:42: invalid state',
    501: '##[error] synthetic build step failed: artifact missing',
    652: 'Segmentation fault (core dumped): synthetic worker beta',
    710: 'Killed',
    750: 'Terminated',
    777: 'AssertionError: synthetic expected 7 received 9',
}


def corpus():
    return ''.join(ERRORS.get(i, f'2026-01-01 INFO synthetic event {i:04}: ordinary progress through the processing pipeline') + ('\n\n' if i in ERRORS else '\n') for i in range(900)).encode()


if len(sys.argv) > 1 and sys.argv[1] == '--emit':
    sys.stdout.buffer.write(corpus())
    sys.exit(int(sys.argv[2]))

binary = str(Path(sys.argv[1]).resolve())
script = str(Path(__file__).resolve())
original = corpus()
with tempfile.TemporaryDirectory(prefix='lmr-corpus-') as state:
    env = dict(os.environ, LM_RESIZER_STATE_DIR=state)
    if os.name == 'nt':
        journal = Path(state) / 'journalctl.cmd'
        env.update(LMR_PYTHON=sys.executable, LMR_REPLAY=script)
        journal.write_bytes(b'@setlocal DisableDelayedExpansion\r\n'
                            b'@"%LMR_PYTHON%" "%LMR_REPLAY%" %1 %2\r\n')
    else:
        journal = Path(state) / 'journalctl'
        journal.write_bytes(Path(script).read_bytes())
        journal.chmod(0o755)
    cases = [('succes', 0, [], [sys.executable, script]), ('echec_filtre', 7, [], [sys.executable, script]), ('echec_brut', 7, ['--raw-on-failure'], [sys.executable, script]), ('journal_succes', 0, ['--stream'], [str(journal)]), ('vue_erreurs', 7, [], [sys.executable, script])]
    for name, code, opts, emitter in cases:
        mode = 'err' if name == 'vue_erreurs' else 'exec'
        cmd = [binary, mode, '--json', *opts, '--', *emitter, '--emit', str(code)]
        out = subprocess.run(cmd, capture_output=True, env=env, check=False)
        assert out.returncode == code, (name, out.returncode, out.stderr)
        if '--stream' in opts:
            # Avec --json, stderr porte le flux et stdout un seul objet JSON.
            assert out.stderr == original, (name, 'flux stderr différent', len(out.stderr))
        report = json.loads(out.stdout)
        assert report['exit_code'] == code, (name, 'code JSON différent', report['exit_code'])
        view = report['output']
        missing = [line for line in ERRORS.values() if line not in view.splitlines()]
        assert not missing, (name, missing)
        if name == 'journal_succes':
            assert len(view.encode()) < len(original), (name, 'aucune réduction', report['filter'], report['compression_steps'])
        hint = report.get('tee_hint')
        if hint:
            assert hint.startswith('[raw: ') and hint.endswith(']'), hint
            id_ = hint[6:-1]
            restored = subprocess.run([binary, 'tee', 'read', id_], capture_output=True, env=env, check=True).stdout
            assert restored == original, (name, len(restored), len(original))
            recovery = 'identique'
        else:
            assert original.decode() in view, (name, 'ni archive ni sortie intégrale')
            recovery = 'sortie intégrale'
        print(json.dumps({'cas': name, 'code': code, 'brut_octets': len(original), 'vue_octets': len(view.encode()), 'erreurs': len(ERRORS), 'erreurs_visibles': len(ERRORS)-len(missing), 'tee': recovery, 'sha256_brut': hashlib.sha256(original).hexdigest()}, ensure_ascii=False))
