const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const read = (file) => fs.readFileSync(path.join(root, file), 'utf8');
const cargoVersion = (file) => {
  const match = read(file).match(/^version = "([^"]+)"/m);
  if (!match) throw new Error(`Missing version in ${file}`);
  return match[1];
};
const version = cargoVersion('Cargo.toml');
if (process.env.RELEASE_TAG && process.env.CONFIRM !== 'PREPARE_DRAFT') {
  throw new Error('Expected PREPARE_DRAFT confirmation');
}
const versions = {
  core: cargoVersion('crates/lm-resizer-core/Cargo.toml'),
  wasm: cargoVersion('crates/lm-resizer-wasm/Cargo.toml'),
  npm: JSON.parse(read('packages/wasm/package.json')).version,
  plugin: JSON.parse(read('.claude-plugin/plugin.json')).version,
  marketplace: JSON.parse(read('.claude-plugin/marketplace.json')).plugins.find(
    (plugin) => plugin.name === 'lm-resizer',
  )?.version,
};
for (const [name, actual] of Object.entries(versions)) {
  if (actual !== version) throw new Error(`${name} version ${actual} differs from ${version}`);
}
const installerDefaults = {
  posix: read('install.sh').match(/LM_RESIZER_VERSION:-([^}]+)}/)?.[1],
  powershell: read('install.ps1').match(/else \{ "([^"]+)" \}/)?.[1],
};
for (const [name, actual] of Object.entries(installerDefaults)) {
  if (actual !== version) throw new Error(`${name} installer default ${actual} differs from ${version}`);
}
// Release signing key (security audit of 21 October 2026): the same key in both installers, and a
// release is never prepared with installers that cannot verify any archive.
const releaseKeys = {
  posix: read('install.sh').match(/^release_key='([A-Za-z0-9+/=]*)'\r?$/m)?.[1],
  powershell: read('install.ps1').match(/^\$releaseKey = '([A-Za-z0-9+/=]*)'\r?$/m)?.[1],
};
if (releaseKeys.posix === undefined || releaseKeys.powershell === undefined) {
  throw new Error('install.sh or install.ps1 has no release key line');
}
if (releaseKeys.posix !== releaseKeys.powershell) {
  throw new Error('install.sh and install.ps1 carry different release keys (scripts/set-release-key.sh)');
}
if (process.env.RELEASE_TAG && !releaseKeys.posix) {
  console.error('RELEASE_KEY_NOT_CONFIGURED: the installers carry no release signing key: run scripts/set-release-key.sh (docs/RELEASE.md)');
  process.exit(1);
}
// Before signing, prepared download commands belong only in the release guide.
for (const file of ['README.md', 'README.fr.md']) {
  const doc = read(file);
  for (const installer of ['install.sh', 'install.ps1']) {
    const pinnedUrl = `https://raw.githubusercontent.com/phuetz/lm-resizer/v${version}/${installer}`;
    if (releaseKeys.posix) {
      if (!doc.includes(pinnedUrl)) throw new Error(`${file} does not pin ${installer} to v${version}`);
    } else {
      if (doc.includes(pinnedUrl)) throw new Error(`${file} offers an unavailable signed installer`);
      if (!read('docs/RELEASE.md').includes(pinnedUrl))
        throw new Error(`docs/RELEASE.md has no prepared ${installer} text for v${version}`);
    }
  }
  if (!releaseKeys.posix && (!doc.includes('docs/RELEASE.md#prepared-installation-text-after-publication') ||
      !doc.includes('](#install-from-source)')))
    throw new Error(`${file} must direct candidate users to an existing-checkout source install`);
}
if (process.env.RELEASE_TAG && process.env.RELEASE_TAG !== `v${version}`) {
  throw new Error(`Tag ${process.env.RELEASE_TAG} differs from v${version}`);
}
console.log(`Release versions aligned: ${version}`);
