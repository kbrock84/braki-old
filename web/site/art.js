import { illustration, registerVectors } from './modern.js'
import { symbol, technical, themeName } from './themes.js'
const vectors = new Map()
// Each sprite is drawn on a 24 px grid. The same vectors are included in canvas exports.
const ink = '#292735', white = '#fffef3'
const p = (color, d) => `<path fill="${color}" d="${d}"/>`
const orange = '#ff8446', gold = '#ffc343', mint = '#60dfad', violet = '#b596ff', blue = '#7db5ff', red = '#ff786d'

const sprites = {
  input: p(ink, 'M5 1h10v2h2v2h2v2h1v4h2v2h1v3h-2v2h-2v2h-2v3H3V3h2z') +
    p('#ffca88', 'M5 2h9v6h5v4h-2v2h-2v2h-2v2h-2v4H4V4h1z') +
    p('#fff1ce','M5 3h8v5h1v1h4v2h-2v2h-2v2h-2v2h-2v4H5z') +
    p(orange,'M15 4h1v2h2v1h-3zM13 18h2v-2h2v-2h2v2h-2v2h-2v2h-2z') +
    p(ink,'M7 6h5v1H7zM7 10h9v1H7zM7 13h6v1H7zM7 16h3v1H7z') +
    p(red,'M20 12h1v1h1v2h-2v-1h-1v-1h1z') + p(white,'M12 19h1v2h-1zM18 14h1v1h-1z'),
  prompt: p(ink,'M10 1h4v4h-1v2h6v2h2v3h2v6h-2v2h-2v2H5v-2H3v-2H1v-6h2V9h2V7h6V5h-1z') +
    p(violet,'M11 2h2v2h-2zM5 8h14v2h1v9h-2v2H6v-2H4v-9h1zM2 13h1v4H2zM21 13h1v4h-1z') +
    p('#e9ddff','M5 8h14v1H6v2H4v-1h1z') + p('#8352db','M19 11h1v8h-2v2H6v-1h11v-2h2z') +
    p(ink,'M7 11h10v1h1v5h-1v1H7v-1H6v-5h1z') + p(white,'M8 13h2v3H8zM14 13h2v3h-2z') +
    p('#ec95b4','M6 18h2v1H6zM16 18h2v1h-2z'),
  run: p(ink,'M3 3h18v1h2v15h-1v2H3v-1H1V5h2z') +
    p(blue,'M3 4h18v1h1v14h-1v1H3v-1H2V5h1z') + p('#c2e4ff','M3 4h18v1H3zM2 5h1v13H2z') +
    p('#477cdc','M21 6h1v13h-1v1H3v-1h17v-1h1z') + p(ink,'M3 7h18v11H3zM17 5h1v1h-1zM19 5h1v1h-1z') +
    p('#394368','M4 8h16v9H4z') + p(white,'M6 9h2v1h1v1h1v1h1v1h-1v1H9v1H8v1H6v-2h2v-1h1v-1H8v-1H6zM12 14h5v2h-5z'),
  ask: p(ink,'M11 1h2v2h2v2h2v2h2v2h2v2h2v2h-2v2h-2v2h-2v2h-2v2h-2v2h-2v-2H9v-2H7v-2H5v-2H3v-2H1v-2h2V9h2V7h2V5h2V3h2z') +
    p(gold,'M11 3h2v2h2v2h2v2h2v2h2v2h-2v2h-2v2h-2v2h-2v2h-2v-2H9v-2H7v-2H5v-2H3v-2h2V9h2V7h2V5h2z') +
    p('#fff1aa','M5 11h2V9h2V7h2V5h2V4h-2v2H9v2H7v2H5zM3 11h2v1H3z') +
    p('#ec8c27','M11 19h2v-2h2v-2h2v-2h2v-2h2v2h-2v2h-2v2h-2v2h-2v2h-2z') +
    p(ink,'M10 7h4v1h1v3h-1v1h-1v2h-2v-3h2V9h-2v1H9V8h1zM11 15h2v2h-2z'),
  group: ['#47968d', '#3bbba7', '#6ae3c8'].map((c,i) => `<g transform="translate(0 ${8-4*i})">`+
    p(ink,'M11 1h2v1h2v1h2v1h2v1h2v1h2v4h-2v1h-2v1h-2v1h-2v1h-2v1h-2v-1H9v-1H7v-1H5v-1H3v-1H1V6h2V5h2V4h2V3h2V2h2z') +
    p(c,'M11 2h2v1h2v1h2v1h2v1h2v1h1v2h-2v1h-2v1h-2v1h-2v1h-4v-1H8v-1H6v-1H4V9H2V7h1V6h2V5h2V4h2V3h2z') +
    p('#227e83','M12 12h2v-1h2v-1h2V9h2V8h2v1h-2v1h-2v1h-2v1h-2v1h-2z') +
    p('#caffef','M3 6h2V5h2V4h2V3h2V2h2v1h-2v1H9v1H7v1H5v1H3z')+'</g>').join(''),
  chat: p(ink,'M4 3h16v1h2v2h1v10h-2v2h-8v1h-2v1H9v1H7v1H5v-4H3v-2H1V6h1V4h2z') +
    p(red,'M4 4h16v1h1v1h1v9h-2v2h-8v1h-2v1H8v1H6v-3H4v-2H2V6h1V5h1z') +
    p('#ffb8ae','M4 4h16v1H5v1H4v2H3V5h1z') + p('#dc4947','M21 7h1v8h-2v2h-8v1h-2v1H8v1H6v-1h2v-1h2v-1h2v-1h7v-2h2z') +
    p(ink,'M6 10h2v2H6zM11 10h2v2h-2zM16 10h2v2h-2z'),
  deploy: p(ink,'M16 1h7v7h-1v3h-2v2h-2v5h-1v2h-2v1h-2v1h-2v-5H9v-2H7v-2H2v-2h1V9h1V7h2V6h5V4h2V2h3zM5 15h2v2h2v2H8v2H6v1H2v-4h1v-2h2z') +
    p('#ebfaff','M16 2h6v6h-1v2h-2v2h-2v2h-3v1H9v-2H8v-3h2V8h2V5h2V3h2z') +
    p('#9dbacf','M18 9h3v1h-2v2h-2v2h-3v1h-4v-1h3v-1h2v-1h2v-2h1z') +
    p(mint,'M16 2h6v6h-1V7h-2V5h-2V3h-1zM6 7h4v1H9v2H7v2H4v-2h1V8h1zM12 16h3v-1h2v3h-2v1h-2v1h-1z') +
    p(ink,'M14 6h3v1h1v3h-1v1h-3v-1h-1V7h1z') + p(blue,'M14 7h3v3h-3z') +
    p(orange,'M5 16h1v2h2v1H7v1H5v1H3v-3h1v-1h1z')+p(gold,'M4 18h2v2H4z'),
  note: p(ink,'M3 2h18v14h-2v2h-2v2h-2v2H3z') + p('#ffe47d','M4 3h16v12h-6v6H4z') +
    p('#fff7c1','M4 3h16v2H4z') + p(gold,'M15 16h3v1h-2v2h-1z') + p('#ae7537','M7 8h10v1H7zM7 11h9v1H7zM7 14h5v1H7z'),
  node: p(ink,'M3 4h18v2h2v12h-2v2H3v-2H1V6h2z') + p('#c3c7d0','M3 5h18v2h1v10h-2v2H4v-2H2V7h1z') +
    p('#f3f5fb','M4 5h16v2h1v9h-2v1H4v-1H3V7h1z') + p('#747890','M7 10h10v1H7zM7 13h6v1H7z'),
  start: p(ink,'M4 1h2v1h5v1h9v9h-8v-1H6v11H4z') + p(mint,'M6 3h5v1h8v7h-6v-1H6z') + p('#24977e','M11 4h2v6h-2z'),
  end: p(ink,'M8 2h8v1h3v2h2v3h1v8h-1v3h-2v2h-3v1H8v-1H5v-2H3v-3H2V8h1V5h2V3h3z') +
    p(mint,'M8 3h8v1h3v2h1v2h1v8h-1v2h-2v2h-2v1H8v-1H6v-2H4v-2H3V8h1V6h2V4h2z') +
    p(ink,'M6 11h2v2h2v1h1v-2h2v-2h2V8h2v2h-1v2h-2v2h-2v2h-2v1H9v-2H7v-2H6z'),
  db: p(ink,'M7 2h10v1h3v2h1v14h-2v2h-3v1H8v-1H5v-2H3V5h1V3h3z') +
    p(blue,'M7 3h10v1h3v14h-2v2h-3v1H9v-1H6v-2H4V5h1V4h2z') +
    p('#c4e7ff','M7 3h10v1h2v2h-2v1H7V6H5V4h2zM6 9h2v10H6z') +
    p(ink,'M4 6h2v1h2v1h8V7h2V6h2v1h-2v1h-2v1H8V8H6V7H4zM4 12h2v1h2v1h8v-1h2v-1h2v1h-2v1h-2v1H8v-1H6v-1H4z'),
}
const alias = { ask:'ask', if:'ask', prompt:'prompt', claude:'prompt', gpt:'prompt', grok:'prompt', ai:'prompt',
  email:'chat', terminal:'run', server:'db', cloud:'group', doc:'input', file:'input', ok:'end', test:'run', edit:'input' }

// The extended library picks up new vector icons directly from Braki.
export function registerIcons(icons) {
  registerVectors(icons)
  for (const [type, path] of icons) {
    vectors.set(type,path)
    if (sprites[type] || alias[type]) continue
    sprites[type] = '<rect x="1" y="1" width="22" height="22" rx="5" fill="#dbeafa" stroke="#302e38"/>'+
      `<path d="${path}" fill="none" stroke="#31496d" stroke-width="2" transform="translate(3 3) scale(.75)" stroke-linecap="round" stroke-linejoin="round"/>`
  }
}
export function pixels() { return globalThis.document?.documentElement.dataset.style === 'pixel' }
export function sprite(type, size = 32) {
  if (technical() || themeName()==='flow') return symbol(type,size,vectors.get(type))
  if (!pixels()) return illustration(type,size)
  const drawing = sprites[alias[type] || type] || sprites.node
  return `<svg class="pixel" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" shape-rendering="crispEdges">${drawing}</svg>`
}
