// Use npm's response, so a package/scope rename cannot desynchronize the recipe.
const fs = require('node:fs');
function packFilename(pack) {
  const entries = Array.isArray(pack) ? pack :
    (pack && typeof pack.filename === 'string' ? [pack] : Object.values(pack || {}));
  if (entries.length !== 1) throw new Error('npm pack must report exactly one package');
  const filename = entries[0]?.filename;
  if (typeof filename !== 'string' || !/^[^/\\]+\.tgz$/.test(filename) || filename.startsWith('.')) {
    throw new Error('npm pack returned an unsafe or missing archive filename');
  }
  return filename;
}
module.exports = { packFilename };
if (require.main === module) {
  const json = fs.readFileSync(0, 'utf8').replace(/^\uFEFF/, '');
  process.stdout.write(packFilename(JSON.parse(json)) + '\n');
}
