// The comparison tool is a measurement reference: its name may appear under bench/ only, never in
// the product's tracked files or in the shipped archive (README, CHANGELOG, notices, docs).
//
//   node bench/public-checks/check-comparison-name.cjs                  tracked text files outside bench/
//   node bench/public-checks/check-comparison-name.cjs <archive.tar.gz>...  text members of shipped archives
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const NAME = /rtk/i;

function isText(bytes) {
  return !bytes.subarray(0, 8000).includes(0);
}

function scanText(label, bytes, hits) {
  if (!isText(bytes)) return;
  bytes.toString('utf8').split('\n').forEach((line, index) => {
    if (NAME.test(line)) hits.push(`${label}:${index + 1}: ${line.trim().slice(0, 120)}`);
  });
}

function trackedOutsideBench(root, excludedGeneratedFiles = []) {
  for (const name of excludedGeneratedFiles) {
    if (!name || name === '.' || name === '..' || name.includes('/') || name.includes('\\')) {
      throw new Error(`invalid generated root filename: ${name}`);
    }
  }
  // A source export has no index of its own. Never use an ancestor's Git
  // index: walk the export instead, excluding generated trees.
  const top = spawnSync('git', ['rev-parse', '--show-toplevel'], { cwd: root, encoding: 'utf8' });
  const sameRoot = top.status === 0 &&
    fs.realpathSync(top.stdout.trim()).toLowerCase() === fs.realpathSync(root).toLowerCase();
  let names;
  if (sameRoot) {
    const listing = spawnSync('git', ['-c', 'core.fsmonitor=false', 'ls-files', '-z'], { cwd: root, maxBuffer: 64 << 20 });
    if (listing.status !== 0) throw new Error(`git ls-files: ${listing.stderr}`);
    names = listing.stdout.toString('utf8').split('\0').filter(Boolean);
  } else {
    const excluded = new Set(['.git', 'target', 'dist', 'node_modules', '_qa', '__pycache__', '.pytest_cache']);
    names = [];
    function walk(dir, prefix = '') {
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const name = prefix ? `${prefix}/${entry.name}` : entry.name;
        if (entry.isDirectory()) {
          if (!excluded.has(entry.name) && name !== 'bench') walk(path.join(dir, entry.name), name);
        } else if (entry.isFile() && !(prefix === '' && excludedGeneratedFiles.includes(name))) names.push(name);
      }
    }
    walk(root);
    names.sort();
  }
  const hits = [];
  for (const name of names) {
    if (name.startsWith('bench/')) continue;
    if (NAME.test(name)) hits.push(`${name}: file name`);
    const file = path.join(root, name);
    if (fs.existsSync(file) && fs.statSync(file).isFile()) scanText(name, fs.readFileSync(file), hits);
  }
  return hits;
}

function inArchive(archive) {
  const list = spawnSync('tar', ['-tf', archive], { encoding: 'utf8', maxBuffer: 64 << 20 });
  if (list.status !== 0) throw new Error(`tar -tf ${archive}: ${list.stderr}`);
  const hits = [];
  // Native Windows tar emits CRLF; the terminator is not part of a member name.
  for (const name of list.stdout.split(/\r?\n/).filter(entry => entry && !entry.endsWith('/'))) {
    if (NAME.test(name)) hits.push(`${path.basename(archive)}:${name}: file name`);
    const body = spawnSync('tar', ['-xOf', archive, name], { maxBuffer: 1 << 30 });
    if (body.status !== 0) throw new Error(`tar -xOf ${archive} ${name}: ${body.stderr}`);
    scanText(`${path.basename(archive)}:${name}`, body.stdout, hits);
  }
  return hits;
}

module.exports = { trackedOutsideBench, inArchive };

if (require.main === module) {
  const archives = process.argv.slice(2);
  const hits = archives.length > 0
    ? archives.flatMap(inArchive)
    : trackedOutsideBench(path.resolve(__dirname, '..', '..'), process.env.LM_RESIZER_SCAN_EXCLUDE ? [process.env.LM_RESIZER_SCAN_EXCLUDE] : []);
  for (const hit of hits) console.error(hit);
  if (hits.length > 0) {
    console.error(`${hits.length} mention(s) of the comparison tool outside bench/`);
    process.exit(1);
  }
  console.log(archives.length > 0
    ? `No comparison tool name in ${archives.length} shipped archive(s)`
    : 'No comparison tool name outside bench/');
}
