const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const test = require('node:test');
const { packFilename } = require('./npm-pack-filename.cjs');

test('both packaging recipes use the npm response', () => {
  for (const file of ['package-wasm.sh', 'package-wasm.ps1']) {
    const recipe = fs.readFileSync(path.join(__dirname, file), 'utf8');
    assert(!recipe.includes('phuetz-lm-resizer-'), `${file}: hard-coded archive namespace`);
    assert(recipe.includes('npm-pack-filename.cjs'), `${file}: npm response helper is not used`);
  }
});

for (const name of ['@sample-scope/context-kit', 'sample-context-kit']) {
  test(`resolves the archive produced by npm for ${name}`, () => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'lmr-pack-name-'));
    try {
      fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify({ name, version: '1.2.3', files: ['README.md'] }));
      fs.writeFileSync(path.join(folder, 'README.md'), 'Synthetic packaging fixture.');
      const done = spawnSync(process.platform === 'win32' ? 'npm.cmd' : 'npm',
        ['pack', '--json', '--ignore-scripts', '--pack-destination', folder],
        { cwd: folder, encoding: 'utf8', timeout: 15000, shell: process.platform === 'win32' });
      assert.equal(done.status, 0, done.stderr);
      const filename = packFilename(JSON.parse(done.stdout));
      assert(fs.existsSync(path.join(folder, filename)), filename);
      assert(filename.endsWith('-1.2.3.tgz'));
    } finally {
      fs.rmSync(folder, { recursive: true, force: true });
    }
  });
}

test('accepts an object response and rejects unsafe archive names', () => {
  assert.equal(packFilename({ sample: { filename: 'sample-1.2.3.tgz' } }), 'sample-1.2.3.tgz');
  for (const value of [[], [{ filename: '../escape.tgz' }], [{ filename: 'x\\escape.tgz' }]]) {
    assert.throws(() => packFilename(value));
  }
});

test('reads npm pack JSON with a UTF-8 BOM from stdin', () => {
  const result = spawnSync(process.execPath, [path.join(__dirname, 'npm-pack-filename.cjs')], {
    input: '\uFEFF[{"filename":"sample-1.2.3.tgz"}]\r\n',
    encoding: 'utf8',
    timeout: 15000,
  });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout.trim(), 'sample-1.2.3.tgz');
});
