import { sprite, pixels } from './art.js'
import { artwork, subtitle, W, H, bounds } from './model.js'
import { esc } from './ui.js'
import { flowCard, insets, technical, technicalCard, themeName } from './themes.js'
import { colorOf } from './color.js'

const tones = { input:'#ff9252', run:'#629df5', group:'#35bda9', ask:'#efbc3a', prompt:'#aa82ee',
  deploy:'#50bf8d', chat:'#ff766e', end:'#43bc96', note:'#f5c64d' }
const trim = (s,n) => [...s].length>n ? [...s].slice(0,n-1).join('') + '…' : s

export function block(node) {
  const type = artwork(node), sub = node.kind === 'group' || node.file
  const accent=colorOf(node)
  const name = node.text || 'Untitled'
  const text = (x,y,size,weight,fill,value,mono=false) =>
    `<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" fill="${fill}" font-family="${mono?'Consolas, monospace':'Segoe UI, Arial, sans-serif'}">${esc(value)}</text>`
  if (node.kind === 'text') return text(12,46,18,600,accent||'var(--ink)',trim(name,21))
  const note = node.kind === 'note'
  let body = `<rect x="3" y="3" width="${W-4}" height="${H-4}" rx="11" fill="var(--shadow)"/>
    <rect x="1" y="1" width="${W-4}" height="${H-4}" rx="11" stroke="var(--line)" stroke-width="1.7" fill="${note?'var(--paper)':'var(--card)'}"/>`
  if (note) {
    if (accent) body=body.replace('var(--paper)','var(--card)')+`<rect x="1" y="1" width="222" height="78" rx="11" stroke="${accent}" stroke-width="2" fill="${accent}" fill-opacity=".23"/>`
    const lines = name.match(/.{1,25}(?:\s|$)|.{1,25}/g) || []
    return body+lines.slice(0,3).map((s,i)=>text(14,26+i*18,14,500,'var(--ink)',s)).join('')
  }
  if (technical()) return technicalCard(node,sprite(type,48))
  if (themeName()==='flow') return flowCard(node)
  if (!pixels()) {
    body = `<rect x="1" y="1" width="${W-3}" height="${H-3}" rx="14" stroke="var(--line)" stroke-width="1.25" fill="var(--card)"/>`
  }
  if (accent) {
    body+=`<rect x="1" y="1" width="222" height="78" rx="${pixels()?11:14}" stroke="${accent}" stroke-width="2.2" fill="${accent}" fill-opacity=".16"/>
      <rect x="7" y="22" width="4" height="36" rx="2" fill="${accent}"/>`
  }
  const art = sprite(type, pixels()?48:47)
  body += `<g transform="translate(14 16)">${art}</g>`
  const long = name.length>16
  body += text(74,37,long?14:16,600,'var(--ink)',trim(name,sub?15:19))
  body += text(74,57,pixels()?13:14,400,'var(--sub)',trim(subtitle(node),18),pixels())
  if (sub) body += '<path stroke="var(--sub)" stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round" d="M199 15h10v10m0-10-10 10"/>'
  return body
}

function curve(a,b,horizontal) {
  const [x,y] = a, [u,v] = b, mid = (y+v)/2, s = Math.sign(u-x), t = Math.sign(v-y)
  const r = Math.min(14,Math.abs(x-u)/2,Math.abs(y-v)/2)
  const at = (x,y) => horizontal ? `${y} ${x}` : `${x} ${y}`
  return `M${at(x,y)} L${at(x,mid-r*t)} Q${at(x,mid)} ${at(x+r*s,mid)} L${at(u-r*s,mid)} Q${at(u,mid)} ${at(u,mid+r*t)} L${at(u,v)}`
}

export function wire(edge, points, graph, direction) {
  const {a,b} = edge
  const A = points[a], B = points[b]
  const h = ['Left','Right'].includes(direction)
  const axis = h ? 'y' : 'x'
  const offset = (key,other) => {
    const siblings = graph.edges.filter(e=>e[key]===edge[key]).sort((i,j)=>points[i[other]][axis]-points[j[other]][axis])
    return (siblings.indexOf(edge)-(siblings.length-1)/2) * Math.min(h?19:56, (h?52:170)/siblings.length)
  }
  const m = offset('a','b'), n = offset('b','a')
  const start=graph.nodes.find(node=>node.id===a), finish=graph.nodes.find(node=>node.id===b)
  let x=A.x+W/2, y=A.y+H/2, u=B.x+W/2, v=B.y+H/2
  let path, cx, cy
  if (a===b) {
    x+=W/2-2; u=x; y-=16; v+=16
    path=`M${x} ${y}h32q12 0 12 12v8q0 12-12 12H${u}`
    cx=x+44; cy=y+16
  } else {
    const flat = Math.abs(y-v)<H+15 || (h && Math.abs(x-u)>W+10)
    if (flat) {
      const sign = Math.sign(u-x)||1
      y+=m*0.32; v+=n*0.32; x+=sign*(W/2-2); u-=sign*(W/2-2)
      x-=sign*insets(start,m*.32,true,sign); u+=sign*insets(finish,n*.32,true,-sign)
      path = curve([y,x],[v,u],true)
    } else {
      const sign = Math.sign(v-y)
      x+=m; u+=n; y+=sign*(H/2-1); v-=sign*(H/2-1)
      y-=sign*insets(start,m,false,sign); v+=sign*insets(finish,n,false,-sign)
      path = curve([x,y],[u,v],false)
    }
    cx=(x+u)/2; cy=(y+v)/2
  }
  const label = trim([edge.outcome,edge.label].filter(Boolean).join(' · '),22)
  const width = Math.max(label.length*7+20,42)
  const tag = /^(yes|ok|true)$/i.test(label) ? 'yes' : /^(no|failed|false)$/i.test(label) ? 'no' : 'label'
  const tagText = label ? `<g transform="translate(${cx} ${cy})">
    <rect x="${-width/2}" y="-12" width="${width}" height="24" rx="7" fill="var(--${tag})" stroke="var(--${tag}Line)"/>
    <text fill="var(--${tag}Ink)" font-family="Consolas, monospace" text-anchor="middle" font-weight="600" font-size="13" y="4">${esc(label)}</text>
  </g>` : ''
  return `<g data-edge="${edge.index}" class="wire">
    <path fill="none" stroke="transparent" stroke-width="18" d="${path}"/>
    ${themeName()==='neon'?`<path fill="none" stroke="var(--wire)" stroke-width="5" opacity=".52" filter="blur(3px)" d="${path}"/>`:''}
    <path fill="none" stroke="var(--wire)" stroke-width="1.8" d="${path}" ${edge.dashed?'stroke-dasharray="6 5"':''}
      ${edge.arrow?'marker-end="url(#arrow)"':''} ${edge.back?'marker-start="url(#arrow)"':''}/>
    ${edge.back?'':`<circle cx="${x}" cy="${y}" r="4" fill="var(--card)" stroke="var(--wire)" stroke-width="1.7"/>`}
    ${tagText}</g>`
}

export function wires(graph,points,direction) {
  return `<defs><marker id="arrow" viewBox="0 0 10 10" refX="9.4" refY="5" markerWidth="6.2" markerHeight="6.2" orient="auto-start-reverse">
    <path fill="var(--wire)" d="M0 0 10 5 0 10z"/></marker></defs>`+
    graph.edges.map(edge=>wire(edge,points,graph,direction)).join('')
}

export function artworkFile(graph,points,direction,css) {
  const box=bounds(points)
  const view=`${box.x-64} ${box.y-50} ${box.w+128} ${box.h+100}`
  const cards = graph.nodes.map(n=>`<g transform="translate(${points[n.id].x} ${points[n.id].y})">${block(n)}</g>`).join('')
  const svg=`<svg xmlns="http://www.w3.org/2000/svg" width="${box.w+128}" height="${box.h+100}" viewBox="${view}">
    <defs><pattern id="dots" width="20" height="20" patternUnits="userSpaceOnUse"><circle cx="1" cy="1" r="1" fill="var(--dot)"/></pattern></defs>
    <g transform="translate(${box.x-64} ${box.y-50})"><rect width="100%" height="100%" fill="var(--board)"/><rect width="100%" height="100%" fill="url(#dots)"/></g>
    ${cards}${wires(graph,points,direction)}</svg>`
  return svg.replace(/var\((--\w+)\)/g,(_,name)=>css.getPropertyValue(name).trim())
}

export function minimap(graph,points,box,viewport) {
  const {x,y,w,h}=box
  const k = Math.min(118/w,73/h)
  const px = a => 74+(a-x-w/2)*k, py = b => 49+(b-y-h/2)*k
  const cards = graph.nodes.map(node=>{
    const dot = points[node.id]
    return `<rect x="${px(dot.x)}" y="${py(dot.y)}" width="${W*k}" height="${H*k}" rx="2" fill="${colorOf(node)||tones[artwork(node)]||'#acafb7'}"/>`
  })
  const paths = graph.edges.map(({a,b})=>{
    const A=points[a],B=points[b]
    return `<path d="M${px(A.x+W/2)} ${py(A.y+H/2)}V${py((A.y+B.y+H)/2)}H${px(B.x+W/2)}V${py(B.y+H/2)}" stroke="var(--sub)" fill="none"/>`
  })
  return paths.join('')+cards.join('')+`<rect x="${px(viewport.x)}" y="${py(viewport.y)}" width="${viewport.w*k}" height="${viewport.h*k}" rx="4" stroke="var(--accent)" stroke-opacity=".65" fill="var(--accent)" fill-opacity=".03"/>`
}
