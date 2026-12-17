import { replace } from './model.js'
import { esc,icon } from './ui.js'

// These are the language's named colors. "Auto" inherits the block type.
export const palette={
  gray:'#64748b',red:'#dc3d43',orange:'#e8702a',yellow:'#d39e00',green:'#2f9e5b',
  teal:'#0d949e',blue:'#3b7ddd',purple:'#8257d9',pink:'#d6489a'
}
export const isColor = word => Object.hasOwn(palette,word)||/^#(?:[\da-f]{3}|[\da-f]{6})$/i.test(word)
export function colorOf(node) {
  const value=node.source.looks.findLast(isColor)
  if (!value) return null
  return palette[value]|| (value.length===4?'#'+[...value.slice(1)].map(c=>c+c).join(''):value).toLowerCase()
}

// Edit only the final look list. Quoted commands and labels can contain
// parentheses, braces, color names, and references of their own.
export function recolor(text,node,color) {
  const {range:[start,end],labelRange,looks}=node.source
  const tail=node.kind==='group'?text.indexOf('{',labelRange[1]):end
  const section=text.slice(start,tail).trimEnd()
  const words=looks.filter(w=>!isColor(w))
  if (color) words.push(color)
  const style=words.length?'('+words.join(' ')+')':''
  const at=section.endsWith(')')&&(looks.length || section.endsWith('()'))?section.lastIndexOf('('):section.length
  return replace(text,[start+at,start+section.length],style)
}

export function colorPanel(n) {
  const active=colorOf(n)
  const swatches={auto:null,...palette}
  const activeWord=Object.keys(swatches).find(k=>swatches[k]===active)
  const hex=active||n.color||palette.gray
  return `<div class="colorPanel">
    <div class="colorTitle"><b>Block color</b><small>${esc(activeWord||'Custom')}</small></div>
    <div class="swatches">${Object.entries(swatches).map(([word,value])=>
      `<button type="button" class="swatch" aria-label="${word==='auto'?'Reset color':word}" aria-pressed="${active===value}" title="${word==='auto'?'Use type default':word+' · '+value}" data-color="${value?word:''}" style="--swatch:${value||'var(--bg)'}">${value?icon('check',14):''}</button>`
    ).join('')}</div>
    <div class="custom"><input aria-label="Custom block color" type="color" value="${hex}">
      <input type="text" aria-label="Hex color" maxlength="7" value="${hex}" spellcheck="false" placeholder="#64748b">
      <button type="button" data-color="" title="Use type default">Reset</button>
    </div>
  </div>`
}

export function bindColor(panel,n,set) {
  const el=panel.querySelector('.colorPanel')
  const picker=el.querySelector('[type=color]'), hex=el.querySelector('[type=text]')
  const apply=value=>{
    if(!set(value)) return
    const next=panel.querySelector('.colorPanel')
    next.outerHTML=colorPanel(n)
    bindColor(panel,n,set)
  }
  for (const b of el.querySelectorAll('[data-color]')) b.onclick=()=>apply(b.dataset.color)
  picker.oninput=()=>hex.value=picker.value
  picker.onchange=()=>apply(picker.value)
  function useHex() {
    const value='#'+hex.value.trim().replace(/^#/,'')
    if (!isColor(value)) {
      hex.setCustomValidity('Use three or six hexadecimal digits, for example #5b21b6.')
      hex.reportValidity()
      return
    }
    apply(value.toLowerCase())
  }
  hex.oninput=()=>hex.setCustomValidity('')
  hex.onchange=useHex
  hex.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();useHex()}}
}
