import datetime
import json
import os
from pathlib import Path
import subprocess
import sys
import time

root = Path.cwd()
proof = root/'.flotte/preuves'
phase = sys.argv[1]
checks = {
    'red': [('archive-name', ['node','bench/public-checks/test-comparison-name.cjs']), ('archive-path', ['node','scripts/test-binary-path-scan.cjs'])],
    'green': [('archive-name', ['node','bench/public-checks/test-comparison-name.cjs']), ('archive-path', ['node','scripts/test-binary-path-scan.cjs'])],
    'final': [
        ('fmt',['cargo','fmt','--all','--check']),
        ('clippy',['cargo','clippy','--workspace','--all-targets','--release','--locked','--offline','--','-D','warnings']),
        ('check-examples',['cargo','check','--release','--examples','--locked','--offline']),
        ('node-docs',['node','scripts/test-source-install-docs.cjs']),
        ('node-paths',['node','scripts/test-release-paths.cjs']),
        ('node-fallback',['node','scripts/test-install-fallback.cjs']),
        ('node-versions',['node','scripts/check-release-version.cjs']),
        ('archive-name',['node','bench/public-checks/test-comparison-name.cjs']),
        ('archive-path',['node','scripts/test-binary-path-scan.cjs']),
        ('python',['python','-m','unittest','discover','-s','bench/public-checks','-p','test*.py','-v']),
        ('captures',['python','bench/public-checks/check_public_captures.py']),
        ('surface',['python','bench/public-checks/check_native_surface.py','.flotte/qa/bin/lm-resizer.exe']),
        ('windows-contract',['python','bench/public-checks/check_windows_contract.py','--binary','.flotte/qa/bin/lm-resizer.exe','--output','.flotte/preuves/windows-contract.final.json']),
        ('demo',['python','scripts/demo.py','.flotte/qa/bin/lm-resizer.exe']),
    ]
}[phase]
results = []
for name, command in checks:
    print(f'START {phase} {name}',flush=True)
    start = time.perf_counter()
    r = subprocess.run(['lm-resizer','exec','--raw-on-failure','--',*command],capture_output=True)
    duration = round((time.perf_counter()-start)*1000,2)
    (proof/f'{phase}-{name}.stdout').write_bytes(r.stdout)
    (proof/f'{phase}-{name}.stderr').write_bytes(r.stderr)
    head = subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip()
    item = dict(name=name,command=command,exit=r.returncode,duration_ms=duration,head=head)
    results.append(item)
    (proof/f'checks-{phase}.json').write_text(json.dumps(results,indent=2),encoding='utf-8')
    with (root/'FICHE-CLONE.md').open('a',encoding='utf-8') as f:
        f.write(f"\n| {datetime.datetime.now().isoformat(timespec='seconds')} | {head[:12]} | {phase}: {' '.join(command)} | code {r.returncode}, {duration} ms |\n")
    print(f'END {name} code={r.returncode} ms={duration}',flush=True)
sys.exit(0 if phase == 'red' or all(r['exit'] == 0 for r in results) else 1)
