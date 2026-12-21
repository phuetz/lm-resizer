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
  localPackageCheck: read('scripts/local-package/check-package.py').match(/== b'lm-resizer ([^']+)'/)?.[1],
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
// A public verification key can precede the signed assets. Keep source-only
// instructions valid until all three entry points offer both pinned downloads.
const files = ['README.md', 'README.fr.md', 'docs/index.html'];
const guide = read('docs/RELEASE.md');
const expected = ['install.sh', 'install.ps1'].map(
  installer => `https://raw.githubusercontent.com/phuetz/lm-resizer/v${version}/${installer}`,
);
const download = /https?:\/\/raw\.githubusercontent\.com\/phuetz\/lm-resizer\/[^\s"'<]+?\/install\.(?:sh|ps1)\b/g;
const advertised = files.some(file => read(file).match(download));
if (advertised && !releaseKeys.posix) throw new Error('Unsigned installer advertised');
for (const url of expected) {
  if (!guide.includes(url)) throw new Error(`docs/RELEASE.md lacks the prepared URL ${url}`);
}
for (const file of files) {
  const doc = read(file);
  const links = doc.match(download) || [];
  if (advertised) {
    if (expected.some(url => !links.includes(url)) || links.some(url => !expected.includes(url))) {
      throw new Error(`${file} must pin both installers to v${version}`);
    }
  } else if (!doc.includes('RELEASE.md#prepared-installation-text-after-publication') ||
             !doc.includes('#install-from-source')) {
    throw new Error(`${file} must link to the source install and prepared release instructions`);
  }
}
if (process.env.RELEASE_TAG && process.env.RELEASE_TAG !== `v${version}`) {
  throw new Error(`Tag ${process.env.RELEASE_TAG} differs from v${version}`);
}
console.log(`Release versions aligned: ${version}`);
