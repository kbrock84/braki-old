import { esc } from './ui.js'
import { artwork, subtitle } from './model.js'
import { colorOf } from './color.js'

export const themes = {
  modern:['Modern','#fafaff','#7660ee'],
  flow:['Flowchart','#f5fafd','#2689c6'],
  blueprint:['Blueprint','#15448e','#9ad9ff'],
  terminal:['Terminal','#071810','#4be790'],
  neon:['Neon','#1b0e31','#f856e0'],
  pixel:['Pixel art','#fff4e4','#ff7437']
}
export const themeName = () => globalThis.document?.documentElement.dataset.style || 'modern'
export const technical = () => ['blueprint','terminal','neon'].includes(themeName())
const drawings = {
  input:'M5 3h10l4 4v14H5zM14 3v6h5M9 13h6M9 17h4',
  run:'M3 4h18v16H3zM7 9l3 3-3 3m6 0h4',
  prompt:'M7 6h10a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4v-6a4 4 0 0 1 4-4zM12 3v3M8 12v2m8-2v2M1 12v3m22-3v3',
  group:'m2 8 10-5 10 5-10 5zM2 12l10 5 10-5M2 16l10 5 10-5',
  db:'M4 6c0-5 16-5 16 0s-16 5-16 0v12c0 5 16 5 16 0V6M4 12c0 5 16 5 16 0',
  ask:'M12 2 22 12 12 22 2 12zM9.8 9.8a2.3 2.3 0 1 1 4 1.5L12 13v.5m0 3v.1',
  end:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M8 12l3 3 5-6',
  start:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M10 8v8l6-4z',
  note:'M3 3h18v12l-6 6H3zM15 21v-6h6M7 8h10M7 12h6',
  chat:'M5 4h14q3 0 3 3v8q0 3-3 3h-7l-6 4v-4H5q-3 0-3-3V7q0-3 3-3M7 10h.1m5 0h.1m5 0h.1',
  deploy:'M6 14Q9 3 21 3q0 12-11 15zM8 10H5l-3 4h4m8 2v3l-4 3v-4m-4-1-3 4 4-2M16 8h.1',
  node:'M3 5h18v14H3zM8 12h8',
  api:'m12 2 9 5v10l-9 5-9-5V7zm0 0v10m0 0 9 5m-9-5-9 5',
}
const alias={claude:'prompt',gpt:'prompt',grok:'prompt',if:'ask',ok:'end',io:'input',terminal:'run'}
const hues={input:'#ffad4c',prompt:'#bf88ff',run:'#59bfff',ask:'#ffe568',group:'#37fdd5',
  deploy:'#46fc98',chat:'#ff6eac',note:'#ffe568',end:'#46fc98',node:'#6fdbff',
  app:'#cf89ff',api:'#68bfff',queue:'#ffae5e',worker:'#5bfcbf',db:'#44ede8'}
const color = type => themeName()==='neon' ? hues[alias[type]||type]||'#5defff' : 'var(--highlight)'

function tube(d,ink,width) {
  const path=(line,opacity,blur=0)=>`<path d="${d}" fill="none" stroke="${ink}" stroke-linecap="round" stroke-linejoin="round" stroke-width="${line}" opacity="${opacity}" ${blur?`filter="blur(${blur}px)"`:''}/>`
  return (themeName()==='neon'?path(width*3.2,.48,2)+path(width*1.8,.25):'')+path(width,1)
}
export function symbol(type,size,vector) {
  const d=drawings[alias[type]||type]||vector||drawings.node
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="-4 -4 32 32" aria-hidden="true">${tube(d,color(type),1.65)}</svg>`
}
const truncate = (s,max) => esc(s.length>max?s.slice(0,max-1)+'…':s)
export function technicalCard(n,art) {
  const ink=colorOf(n)||color(artwork(n)), style=themeName()
  if (colorOf(n)) art=art.replaceAll(color(artwork(n)),ink)
  const neon=style==='neon', terminal=style==='terminal'
  const border=neon?'M17 1H209Q224 1 224 16V65Q224 80 209 80H17Q2 80 2 65V16Q2 1 17 1Z':
    terminal?'M1 1H224V80H1Z':'M1 1H211L225 15V81H1Z'
  const corners=style==='blueprint'?tube('M-2 9V-2H9M215 83h12V72M206 1v17h19',ink,1.5):''
  return `<path d="${border}" fill="var(--card)"/>${tube(border,ink,neon?1.5:1.2)}${corners}
    <g transform="translate(10 17)">${art}</g>
    <text x="64" y="37" fill="var(--ink)" font-family="${neon?'Segoe UI, sans-serif':'Consolas, monospace'}" font-weight="600" font-size="${n.text.length>15?14:16}">${truncate(n.text,18)}</text>
    <text x="64" y="58" font-size="13" font-family="Consolas, monospace" fill="${ink}">${terminal?'&gt; ':''}${truncate(subtitle(n),17)}${terminal?' _':''}</text>`
}

export function shape(n) {
  if (n.kind==='group'||n.file) return 'process'
  const looks=n.source.looks
  const override=looks.findLast(l=>['box','round','pill','circle','diamond','hexagon','slant','cylinder','page'].includes(l))
  if (override) return override
  return ({start:'pill',end:'pill',input:'slant',io:'slant',ask:'diamond',if:'diamond',
    db:'cylinder',doc:'page',file:'page',process:'process',api:'hexagon'})[n.kind] || 'box'
}

export function flowCard(n) {
  const d={
    diamond:'M113 1 224 41 113 81 2 41Z',
    hexagon:'M25 2H201L224 41 201 80H25L2 41Z',
    slant:'M26 2H224L200 80H2Z',
    cylinder:'M11 14C11-2 215-2 215 14V66C215 84 11 84 11 66ZM11 14C11 30 215 30 215 14',
    page:'M3 2H223V69C145 35 90 105 3 69Z',
    process:'M2 2H224V80H2ZM17 2V80M209 2V80',
    box:'M2 2H224V80H2Z'
  }
  const kind=shape(n), ink=colorOf(n)||n.color||'#3281d3'
  const outline = d[kind]?`<path d="${d[kind]}"/>`:kind==='circle'?'<circle cx="113" cy="41" r="40"/>':
    `<rect x="2" y="1" width="222" height="80" rx="${kind==='pill'?40:12}"/>`
  const max=kind==='circle'?9:kind==='diamond'?17:22
  const label=n.text||'Untitled'
  return `<g fill="var(--card)">${outline}</g>
    <g fill="${ink}" fill-opacity=".105" stroke="${ink}" stroke-width="2" stroke-linejoin="round">${outline}</g>
    <text x="113" y="${kind==='cylinder'?54:46}" fill="var(--ink)" font-size="${label.length>15?14:16}" font-family="Segoe UI, sans-serif" font-weight="600" text-anchor="middle">${truncate(label,max)}</text>`
}

// Insets keep incoming and outgoing arrowheads on sloped boundaries.
export function insets(node,across,flat,sign) {
  if (themeName()!=='flow') return 0
  const kind=shape(node)
  if (kind==='diamond') return Math.abs(across)*(flat?111/40:40/111)
  if (kind==='slant' && flat) return 12+sign*across*24/78
  if (kind==='circle') return (flat?111:40)-Math.sqrt(Math.max(0,1600-across*across))
  if (kind==='cylinder') return flat?9:Math.pow(across/102,2)*12
  if (kind==='page' && sign>0 && !flat) return 12
  if (kind==='hexagon' && flat) return 23*Math.abs(across)/39
  return 0
}
