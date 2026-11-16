const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

// Scope changes must reach both recipes; inspect the calls as well as npm's real response.
for (const file of ['package-wasm.sh', 'package-wasm.ps1']) {
  const recipe = fs.readFileSync(path.join(__dirname, file), 'utf8');
  assert(!recipe.includes('phuetz-lm-resizer-'), `${file}: hard-coded archive namespace`);
  assert(recipe.includes('npm-pack-filename.cjs'), `${file}: npm response helper is not used`);
}
const { packFilename } = require('./npm-pack-filename.cjs');
for (const name of ['@sample-scope/context-kit', 'sample-context-kit']) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'lmr-pack-name-'));
  try {
    fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify({ name, version:'1.2.3', files:['README.md'] }));
    fs.writeFileSync(path.join(folder, 'README.md'), 'Synthetic packaging fixture.');
    const done = spawnSync(process.platform === 'win32' ? 'npm.cmd' : 'npm',
      ['pack', '--json', '--ignore-scripts', '--pack-destination', folder],
      { cwd:folder, encoding:'utf8', timeout:15000, shell:process.platform === 'win32' });
    assert.equal(done.status,0,done.stderr);
    const filename = packFilename(JSON.parse(done.stdout));
    assert(fs.existsSync(path.join(folder, filename)),filename);
    assert(filename.endsWith('-1.2.3.tgz'));
  } finally { fs.rmSync(folder, { recursive:true, force:true }); }
}
assert.equal(packFilename({sample:{filename:'sample-1.2.3.tgz'}}),'sample-1.2.3.tgz');
for (const value of [[], [{filename:'../escape.tgz'}], [{filename:'x\\escape.tgz'}]]) {
  assert.throws(() => packFilename(value));
}
console.log('npm pack: scoped and unscoped real archives resolved; both recipes use the response; unsafe names rejected');
