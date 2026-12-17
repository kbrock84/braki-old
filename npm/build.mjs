// Lays out the npm packages in npm/dist: one per platform holding its binary,
// and `braki` itself, which depends on all of them.
//
//   node npm/build.mjs             just this machine, from target/release
//   node npm/build.mjs <folder>    every platform, from <folder>/<rust target>/
import { execFileSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

// Keep in step with .github/workflows/release.yml.
const PLATFORMS = {
  'win32-x64': 'x86_64-pc-windows-msvc',
  'win32-arm64': 'aarch64-pc-windows-msvc',
  'darwin-x64': 'x86_64-apple-darwin',
  'darwin-arm64': 'aarch64-apple-darwin',
  'linux-x64': 'x86_64-unknown-linux-musl',
  'linux-arm64': 'aarch64-unknown-linux-musl',
};

const root = join(import.meta.dirname, '..');
const dist = join(import.meta.dirname, 'dist');
const artifacts = process.argv[2];

const manifest = readFileSync(join(root, 'Cargo.toml'), 'utf8');
const field = (name) => new RegExp(`^${name} = "(.*)"`, 'm').exec(manifest)[1];
const common = {
  version: field('version'),
  description: field('description'),
  license: field('license'),
  repository: { type: 'git', url: `git+${field('repository')}.git` },
};
const license = [join(root, 'LICENSE'), 'LICENSE'];

function writePackage(name, files, details) {
  const folder = join(dist, name);
  mkdirSync(folder, { recursive: true });
  for (const [from, to] of files) copyFileSync(from, join(folder, to));
  writeFileSync(join(folder, 'package.json'), `${JSON.stringify({ name, ...common, ...details }, null, 2)}\n`);
  console.log(`npm/dist/${name}`);
  return folder;
}

/** The licences of everything that is built into a binary. They ask to be passed on with it. */
function notices(target) {
  const call = ['metadata', '--format-version', '1', '--locked', '--filter-platform', target];
  const { packages, resolve } = JSON.parse(execFileSync('cargo', call, { cwd: root, maxBuffer: 1 << 28 }));
  const nodes = new Map(resolve.nodes.map((node) => [node.id, node]));
  const used = new Set();
  const visit = (id) => {
    if (used.has(id)) return;
    used.add(id);
    for (const { pkg, dep_kinds } of nodes.get(id).deps) if (dep_kinds.some(({ kind }) => kind === null)) visit(pkg);
  };
  visit(resolve.root);
  used.delete(resolve.root);
  const parts = packages.filter(({ id }) => used.has(id)).map(({ name, version, license, manifest_path }) => {
    const folder = dirname(manifest_path);
    const files = readdirSync(folder).filter((file) => /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(file));
    if (!files.length) throw new Error(`${name} comes without the text of its licence`);
    const texts = files.map((file) => readFileSync(join(folder, file), 'utf8').trim());
    return [`${name} ${version} (${license})`, ...texts].join('\n\n');
  });
  return ['braki is built with these.', ...parts].join(`\n\n${'-'.repeat(80)}\n\n`) + '\n';
}

rmSync(dist, { recursive: true, force: true });
const here = `${process.platform}-${process.arch}`;
const names = artifacts ? Object.keys(PLATFORMS) : [here];
for (const platform of names) {
  const [os, cpu] = platform.split('-');
  const binary = os === 'win32' ? 'braki.exe' : 'braki';
  const from = artifacts ? join(artifacts, PLATFORMS[platform]) : join(root, 'target', 'release');
  const folder = writePackage(`braki-${platform}`, [[join(from, binary), binary], license], {
    os: [os],
    cpu: [cpu],
    files: [binary, 'THIRD-PARTY.txt'],
  });
  writeFileSync(join(folder, 'THIRD-PARTY.txt'), notices(PLATFORMS[platform]));
  // Uploading build artifacts loses the executable bit.
  chmodSync(join(folder, binary), 0o755);
}
writePackage('braki', [[join(root, 'npm', 'braki.js'), 'braki.js'], [join(root, 'README.md'), 'README.md'], license], {
  bin: { braki: 'braki.js' },
  files: ['braki.js'],
  engines: { node: '>=18' },
  optionalDependencies: Object.fromEntries(names.map((platform) => [`braki-${platform}`, common.version])),
});
