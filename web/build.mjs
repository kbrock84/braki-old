import { execFileSync } from 'node:child_process'
import { cpSync, readFileSync, writeFileSync, existsSync } from 'node:fs'
import { createServer } from 'node:http'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
execFileSync('cargo', ['rustc', '--lib', '--locked', '--release', '--target', 'wasm32-unknown-unknown', '--crate-type', 'cdylib'], { stdio: 'inherit' })
const target = process.env.CARGO_TARGET_DIR || 'target'
cpSync('web/site', 'web/dist', { recursive: true })
cpSync(`${target}/wasm32-unknown-unknown/release/braki.wasm`, 'web/dist/braki.wasm')
cpSync('docs/guide.md', 'web/dist/guide.md')
writeFileSync('web/dist/CNAME', 'braki.dev\n')

if (process.argv.includes('--serve')) {
  const types = { html:'text/html', js:'text/javascript', css:'text/css', wasm:'application/wasm', svg:'image/svg+xml' }
  const port = Number(process.env.PORT || 4173)
  createServer((req, res) => {
    const name = new URL(req.url, 'http://localhost').pathname.slice(1) || 'index.html'
    if (!/^[\w.-]+\.\w+$/.test(name)) return res.writeHead(404).end()
    const path = ['web/site/', 'web/dist/'].map(root => root + name).find(existsSync)
    if (!path) return res.writeHead(404).end()
    res.writeHead(200, { 'Content-Type': types[name.split('.').pop()] || 'text/plain', 'Cache-Control':'no-store' })
    res.end(readFileSync(path))
  }).listen(port, '127.0.0.1', () => console.log(`http://127.0.0.1:${port}`))
}
