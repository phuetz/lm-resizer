// Guard the source install paths for both shells; no downloads or builds.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const version = fs.readFileSync('Cargo.toml', 'utf8').match(/^version\s*=\s*"([^"]+)"/m)?.[1];
if (!version) throw new Error('Cargo.toml: package version required');
const versionPattern = version.replace(/\./g, '\\.');
const clonePattern = new RegExp(`git clone --branch v${versionPattern} https://github\\.com/phuetz/lm-resizer\\.git`);
const branchClone = /\bgit\s+clone\s+--branch\b/;
// Before a candidate has a key, the clone command belongs only in the release guide.
if (/^release_spki_der=''\r?$/m.test(fs.readFileSync('install.sh', 'utf8'))) {
  for (const file of ['README.md', 'README.fr.md', 'docs/GUIDE.md', 'docs/GUIDE.fr.md', 'docs/index.html']) {
    assert.doesNotMatch(fs.readFileSync(file, 'utf8'), branchClone,
      `${file}: unpublished candidate must use an existing checkout`);
  }
}
for (const file of ['docs/GUIDE.md', 'docs/GUIDE.fr.md', 'docs/CLAUDE_CODEX.md']) {
  const doc = fs.readFileSync(file, 'utf8');
  const blocks = [...doc.matchAll(/(?:```|~~~)powershell\r?\n([\s\S]*?)(?:```|~~~)/g)].map(m => m[1]);
  const source = blocks.find(b => b.includes('cargo install'));
  assert.ok(source, `${file}: missing PowerShell source install`);
  assert.match(source, /Join-Path \$env:USERPROFILE '\.local'/, `${file}: explicit user prefix`);
  assert.match(source, /cargo install --quiet --path \. --locked --root "\$installRoot"/);
  assert.match(source, /\$env:Path = "\$installRoot\\bin;\$env:Path"/);
  assert.match(source, /lm-resizer --version/);
  assert.doesNotMatch(source, /export |\$HOME/);
  assert.match(doc, /MSVC/);
}

// A newcomer with the distribution Cargo must be able to select our MSRV.
const pin = fs.readFileSync('rust-toolchain.toml', 'utf8');
const channel = pin.match(/channel\s*=\s*"([0-9.]+)"/)?.[1];
assert.ok(channel, "numeric pinned toolchain required");
assert.match(pin, /profile\s*=\s*"minimal"/);
for (const component of ['rustfmt', 'clippy']) assert.ok(pin.includes(`"${component}"`));
for (const file of ['docs/GUIDE.md', 'docs/GUIDE.fr.md']) {
  const doc = fs.readFileSync(file, 'utf8');
  assert.match(doc, /https:\/\/sh\.rustup\.rs/);
  assert.match(doc, /https:\/\/static\.rust-lang\.org\/rustup\/dist\/x86_64-pc-windows-msvc\/rustup-init\.exe/);
  assert.match(doc, /Join-Path \$env:TEMP 'rustup-init\.exe'/, `${file}: rustup installer requires its original basename`);
  const installers = doc.split(/\r?\n/).filter(line => line.includes('--default-toolchain'));
  assert.ok(installers.length >= 2, `${file}: both installers must pin their toolchain`);
  for (const line of installers) {
    assert.equal(line.match(/--default-toolchain\s+([0-9.]+)/)?.[1], channel,
      `${file}: every installer must match rust-toolchain.toml`);
  }
  assert.match(doc, /\. "\$HOME\/\.cargo\/env"/);
  // A published source tag does not imply a binary release.
  if (!branchClone.test(doc)) {
    assert.match(doc, /existing checkout|checkout existant/);
    assert.match(fs.readFileSync('docs/RELEASE.md', 'utf8'), clonePattern);
  } else {
    assert.match(doc, clonePattern);
    assert.match(doc, /cd lm-resizer/);
  }
  assert.match(doc, /ca-certificates curl git gcc g\+\+ libc6-dev/);
  assert.match(doc, /rust-toolchain\.toml/);
  assert.match(doc, new RegExp(`lm-resizer ${versionPattern}`));
  assert.match(doc, /\[raw: [a-f0-9]{12}\]/);
  assert.match(doc, /\.log/);
  const uninstall = doc.split(/^## (?:Uninstall|Désinstaller|Désinstallation)\s*$/m)[1]?.split(/^## /m)[0];
  assert.ok(uninstall, `${file}: missing uninstall instructions`);
  assert.doesNotMatch(uninstall, /rm -rf|Remove-Item[^\r\n]*-Recurse|tee purge --all/,
    `${file}: uninstall must leave unrelated files in a shared state directory alone`);
  assert.match(uninstall, /ccr\.sqlite3-wal/);
  assert.match(uninstall, /exec-history\.jsonl/);
  assert.match(uninstall, /install\.ps1[\s\S]*?PATH[\s\S]*?where\.exe lm-resizer/,
    `${file}: explain how to check the Windows PATH after removing the binary`);
  for (const m of doc.matchAll(/(?:```|~~~)(?:bash|sh)\r?\n([\s\S]*?)(?:```|~~~)/g)) {
    if (process.platform !== 'win32') {
      // A file avoids a synchronous stdin pipe hanging on restricted hosts.
      const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'lmr-shell-syntax-'));
      try {
        const sample = path.join(scratch, 'sample.sh');
        fs.writeFileSync(sample, m[1], { mode: 0o600 });
        const check = require('node:child_process').spawnSync('bash', ['-n', sample],
          { encoding: 'utf8', timeout: 10000 });
        assert.equal(check.status, 0, `${file}: invalid shell example: ${check.error || check.stderr}`);
      } finally {
        fs.rmSync(scratch, { recursive: true, force: true });
      }
    }
  }
}
// Windows Node fallback: the script it writes is the script PowerShell runs, at the released version.
{
  const doc = fs.readFileSync('docs/WINDOWS.md', 'utf8');
  const keyed = /^\$releaseSpkiDer = '[A-Za-z0-9+/=]+'\r?$/m.test(fs.readFileSync('install.ps1', 'utf8'));
  if (keyed) {
    assert.doesNotMatch(doc, /ne porte pas encore de clé/,
      'docs/WINDOWS.md: this installer already contains the verification key');
  }
  for (const example of ['where.exe lm-resizer', 'lm-resizer tee list', 'cmd.exe /d /u /c', 'LM_RESIZER_SKIP_PATH_UPDATE']) {
    assert.ok(doc.includes(example), `docs/WINDOWS.md: missing ${example}`);
  }
  const written = [...doc.matchAll(/createWriteStream\('([^']+)'/g)].map(m => m[1]);
  const run = [...doc.matchAll(/-File \.\\(lm-install-[^\s`]+\.ps1)/g)].map(m => m[1]);
  assert.ok(written.length > 0, 'docs/WINDOWS.md: Node fallback missing');
  assert.deepEqual(run, written, 'docs/WINDOWS.md: the Node fallback must run the file it wrote');
  for (const name of written) assert.equal(name, `lm-install-${version}.ps1`, `docs/WINDOWS.md: ${name} is not ${version}`);
  for (const m of doc.matchAll(/phuetz\/lm-resizer\/v([0-9.]+)\//g)) {
    assert.equal(m[1], version, `docs/WINDOWS.md: URL pinned to v${m[1]}, Cargo.toml is ${version}`);
  }
}
console.log('Source install documentation: Rustup, clone, prerequisites, samples, Bash and PowerShell checked');
