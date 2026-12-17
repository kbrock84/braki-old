#!/usr/bin/env node
// Hands over to the braki binary for this machine, which npm installed as an
// optional dependency. package.json lists one package per platform.
const { spawnSync } = require('node:child_process');

const name = `braki-${process.platform}-${process.arch}`;
const file = process.platform === 'win32' ? 'braki.exe' : 'braki';

let binary;
try {
  binary = require.resolve(`${name}/${file}`);
} catch {
  console.error(
    `braki: the package ${name} is missing. Either there is no build for this machine, or\n` +
      'npm skipped optional dependencies; reinstall without --omit=optional, or use cargo install.',
  );
  process.exit(2);
}

const { status, error } = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });
if (error) console.error(`braki: ${error.message}`);
process.exit(status ?? 2);
