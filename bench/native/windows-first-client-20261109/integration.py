import json
import os
from pathlib import Path
import shutil
import subprocess

root = Path.cwd()
qa = root/'.flotte/qa'
project = qa/'projet agent été'
project.mkdir(exist_ok=True)
binary = qa/'bin/lm-resizer.exe'
events = []

def run(*args, data=None, expected=0):
    r = subprocess.run([binary, *map(str,args)], input=data, capture_output=True, timeout=30)
    events.append(dict(args=list(map(str,args)), exit=r.returncode, stdout=r.stdout.decode('utf-8',errors='replace'), stderr=r.stderr.decode('utf-8',errors='replace')))
    assert r.returncode == expected, events[-1]
    return r

try:
    for agent in ['claude','codex']:
        dest = project/f'.{agent}/skills/lm-resizer'
        dest.parent.mkdir(parents=True, exist_ok=True)
        # The documented source is present in source and in the release stage.
        shutil.copytree(root/'skills/lm-resizer', dest, dirs_exist_ok=True)
        assert (dest/'SKILL.md').read_bytes() == (root/'skills/lm-resizer/SKILL.md').read_bytes()
    run('install','--client','claude','--scope','project','--project-dir',project)
    mcp = json.loads((project/'.mcp.json').read_text(encoding='utf-8'))['mcpServers']['lm-resizer']
    messages = [dict(jsonrpc='2.0',id=1,method='initialize',params=dict(protocolVersion='2024-11-05',capabilities={},clientInfo=dict(name='windows-first-client',version='1'))),dict(jsonrpc='2.0',method='notifications/initialized'),dict(jsonrpc='2.0',id=2,method='tools/list',params={})]
    data = ''.join(json.dumps(m)+'\n' for m in messages).encode()
    child = subprocess.run([mcp['command'],*mcp.get('args',[])],input=data,capture_output=True,timeout=15,env={**os.environ,**mcp.get('env',{})})
    replies = [json.loads(line) for line in child.stdout.splitlines() if line.strip()]
    assert child.returncode == 0, child.stderr
    assert any(r.get('id') == 2 and r.get('result',{}).get('tools') for r in replies), (replies,child.stderr)
    events.append(dict(mcp_command=mcp['command'], mcp_exit=child.returncode, mcp_replies=replies))
    (project/'AGENTS.md').write_text('# Projet synthétique\nConserver cette ligne.\n',encoding='utf-8')
    before = (project/'AGENTS.md').read_bytes()
    run('install-hooks','--client','codex','--project-dir',project,'--force')
    run('install-hooks','--client','claude','--project-dir',project,'--force')
    assert b'lm-resizer' in (project/'AGENTS.md').read_bytes()
    run('init-native-hooks','--client','all','--project-dir',project)
    for config in ['.codex/hooks.json','.claude/settings.json']:
        json.loads((project/config).read_text(encoding='utf-8'))
    event = dict(tool_name='Bash',tool_input=dict(command='git log -100',description='Essai synthétique'))
    for agent in ['codex','claude']:
        r = run('hook','--client',agent,'--event','PreToolUse',data=json.dumps(event).encode())
        reply = json.loads(r.stdout)
        assert 'lm-resizer' in json.dumps(reply) and 'exec' in json.dumps(reply), reply
    run('uninstall-hooks','--client','all','--project-dir',project)
    assert (project/'AGENTS.md').read_bytes() == before
    run('uninstall','--client','claude','--scope','project','--project-dir',project)
    assert 'lm-resizer' not in json.loads((project/'.mcp.json').read_text(encoding='utf-8')).get('mcpServers',{})
    status = 'PASS'
except Exception as e:
    status = 'FAIL'
    events.append(dict(error=repr(e)))
(root/'.flotte/preuves/integration.json').write_text(json.dumps(dict(result=status,events=events),indent=2,ensure_ascii=False),encoding='utf-8')
print(f'Agent integration: {status}; {len(events)} recorded operations')
if status != 'PASS':
    print(events[-1])
    raise SystemExit(1)
