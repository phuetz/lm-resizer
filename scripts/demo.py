#!/usr/bin/env python3
"""Exercise the real CLI, compare recovered bytes and preserve a failing status."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
binary = str(Path(sys.argv[1]).resolve()) if len(sys.argv) > 1 else 'lm-resizer'
with tempfile.TemporaryDirectory(prefix='lm-resizer-demo-') as state:
    env = dict(os.environ, LM_RESIZER_STATE_DIR=state, LM_RESIZER_TEE='1', LM_RESIZER_TRACKING='1')

    def run(args, code=0):
        result = subprocess.run([binary, *args], cwd=root, env=env, capture_output=True)
        assert result.returncode == code, (result.returncode, result.stderr)
        return result.stdout

    fixture = 'fixtures/json-synthetic/json-jobs.txt'
    original = (root / fixture).read_bytes()
    report = json.loads(run(['tool-output', '--json', '--command', 'curl', '--input', fixture]))
    match = re.fullmatch(r'\[raw: ([a-f0-9]+)\]', report['tee_hint'])
    assert match, 'missing recovery identifier'
    assert run(['tee', 'read', match[1]]) == original
    assert report['compressed_bytes'] < report['original_bytes']
    failure = json.loads(run(['exec', '--json', '--raw-on-failure', '--', sys.executable, '-c',
                             "import sys; print('ERROR: synthetic failure'); sys.exit(7)"], 7))
    assert 'ERROR: synthetic failure' in failure['output']
    print(json.dumps(dict(fixture=fixture, **{key: report[key] for key in [
        'original_bytes', 'compressed_bytes', 'original_tokens', 'compressed_tokens',
        'tokenizer', 'token_count_method']}, recovered_exactly=True,
        failure_exit_code=failure['exit_code'], failure_visible=True), indent=2))
