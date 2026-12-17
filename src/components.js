// Runs under the user's own Node to draw .tsx and .jsx templates. Reads one JSON
// request per line and answers each with one line: { ok } or { error }.
const { createRequire } = require('node:module');
const { createInterface } = require('node:readline');

// Stdout carries the answers, so anything a component logs goes to stderr.
console.log = console.info = console.debug = console.error;

const loaded = new Map();

function load(file) {
  // Everything comes from the project that owns the template.
  const require = createRequire(file);
  const need = (name) => {
    try {
      return require(name);
    } catch (problem) {
      if (problem.code !== 'MODULE_NOT_FOUND') throw problem;
      throw new Error('needs esbuild, react and react-dom; install them next to your diagrams');
    }
  };
  const esbuild = need('esbuild');
  const { createElement } = need('react');
  const { renderToStaticMarkup } = need('react-dom/server');
  const { outputFiles } = esbuild.buildSync({
    entryPoints: [file],
    bundle: true,
    write: false,
    format: 'cjs',
    platform: 'node',
    packages: 'external',
    jsx: 'automatic',
    logLevel: 'silent',
  });
  const module = { exports: {} };
  new Function('module', 'exports', 'require', outputFiles[0].text)(module, module.exports, require);
  const { default: component, size } = module.exports;
  if (typeof component !== 'function') throw new Error('must export a component as its default export');
  loaded.set(file, (props) => renderToStaticMarkup(createElement(component, props)));
  return size ?? null;
}

createInterface({ input: process.stdin }).on('line', (line) => {
  let answer;
  try {
    const { file, props } = JSON.parse(line);
    answer = { ok: props ? loaded.get(file)(props) : load(file) };
  } catch (problem) {
    answer = { error: String(problem?.message ?? problem) };
  }
  process.stdout.write(`${JSON.stringify(answer)}\n`);
});
