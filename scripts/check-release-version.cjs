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
// The pinned public key is base64-encoded DER SubjectPublicKeyInfo (SPKI).
// Both installers must contain exactly one assignment with the same value.
function readPin(file, pattern) {
  const matches = [...read(file).matchAll(pattern)];
  if (matches.length !== 1) throw new Error(file + ': expected one public release key');
  return matches[0][1];
}
const releaseKeys = {
  posix: readPin('install.sh', /^release_spki_der='([A-Za-z0-9+/=]*)'\r?$/gm),
  powershell: readPin('install.ps1', /^\$releaseSpkiDer = '([A-Za-z0-9+/=]*)'\r?$/gm),
};
if (releaseKeys.posix !== releaseKeys.powershell) {
  throw new Error('install.sh and install.ps1 carry different release keys (scripts/set-release-key.sh)');
}
if (releaseKeys.posix) {
  const spki = { format: 'der', type: 'spki' };
  const key = require('node:crypto').createPublicKey({
    ...spki, key: Buffer.from(releaseKeys.posix, 'base64'),
  });
  if (key.asymmetricKeyType !== 'rsa' || !(key.asymmetricKeyDetails?.modulusLength >= 3072) ||
      key.export(spki).toString('base64') !== releaseKeys.posix) {
    throw new Error('Expected a canonical RSA public key (SPKI, at least 3072 bits)');
  }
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
