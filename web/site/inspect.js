import { $, button, close, esc, icon } from './ui.js'
import { byId, connection, expression, label, named, quoted, replace, steps, title } from './model.js'
import { sprite } from './art.js'
import { bindColor, colorPanel, isColor } from './color.js'

const panel=$('#inspector')
const field=(caption,name,value,extra='')=>`<label>${caption}<input name="${name}" value="${esc(value)}" ${extra}></label>`
const select=(caption,name,choices,current)=>`<label>${caption}<select name="${name}">${choices.map(k=>`<option value="${esc(k)}" ${k===current?'selected':''}>${esc(title(k))}</option>`).join('')}</select></label>`
const end=`<p class="formError" role="alert"></p><footer>${button('remove','trash','Delete','danger')}<button type="submit" class="primary">Apply</button></footer>`
const workLabels={run:'Command',input:'Default value',ask:'Question details'}
export function inspectNode(n,model,types,commit,setColor) {
  const {source:s,kind,id}=n
  const group=kind==='group'
  const kinds = s.step ? steps : [...new Set([kind,...types.filter(t=>!steps.includes(t)&&t!=='group')])]
  const chips = model.nodes.filter(a=>a.source.step && a.id!==id && named(a))
  const insert=chips.map(a=>`<button type="button" data-result="${a.id}">\${${a.id}}</button>`).join('')
  const agent=['prompt','claude','gpt','grok'].includes(kind) && s.step
  const canEdit=s.looks.join(' ').includes('can edit')
  const looks=s.looks.filter(w=>!isColor(w)).join(' ').replace(/\bcan edit\b/,'').trim()
  panel.hidden=false
  panel.innerHTML=`<div class="heading">${sprite(n.file?'group':kind)}<h2>${esc(title(n.file?'group':kind))}</h2>${close}</div>
    <div class="ref">${named(n)?`{${id}}`:'Unnamed block'}</div>
    ${colorPanel(n)}
    ${group||n.file?button('open','layers','Open sub-diagram','border wide'):''}
    <form>
      ${kind==='note' || kind==='text' ? `<label>Text<textarea name="label" rows="4">${esc(s.label)}</textarea></label>` : field('Label','label',s.label,'required')}
      ${!group&&!n.file?select('Type','kind',kinds,kind):''}
      ${s.step?`<label>${workLabels[kind]||'Instructions'}<textarea name="work" rows="5" placeholder="${kind==='run'?'git status':agent?'Use the label as instructions':'Optional'}">${esc(s.work)}</textarea></label>
        ${chips.length && kind!=='input'?`<small>Insert a result</small><div class="chips">${insert}</div>`:''}
        ${agent?`<label class="check"><input type="checkbox" name="write" ${canEdit?'checked':''}> Allow agent to edit files</label>`:''}`:
          group?'':`<label>Details<textarea name="details" rows="2" placeholder="One detail per line">${esc(s.details.join('\n'))}</textarea></label>`}
      ${!group?field('Looks and options','looks',looks,'placeholder="dashed, thick"'):''}
      ${end}
    </form>
    <div class="stack">${button('link','connect','Connect to…')}${button('locate','code','Find in code')}</div>`
  bindColor(panel,n,value=>{
    const next=setColor(n,value)
    if (!next) return false
    Object.assign(s,next.source)
    n.color=next.color
    return true
  })
  const form=panel.querySelector('form')
  form.onclick=event=>{
    const key=event.target.dataset.result
    if (key) {
      const el=form.elements.work
      el.setRangeText('${'+key+'}',el.selectionStart,el.selectionEnd,'end')
      el.focus()
    }
  }
  form.onsubmit=event=>{
    event.preventDefault()
    const data=Object.fromEntries(new FormData(form))
    const name=data.label.trim()
    if (group) {
      return commit(text=>{
        const [a,b]=s.labelRange
        return replace(text,[a,b],text[a-1]==='"' ? quoted(name).slice(1,-1) : label(name))
      })
    }
    const options=data.looks.trim().split(/[\s,]+/).filter(Boolean)
    if (!options.some(isColor)) options.push(...s.looks.filter(isColor))
    if (data.write) options.push('can','edit')
    if (/[()]/.test(data.looks)) return $('.formError').textContent='Use words without parentheses.'
    const nextKind=data.kind||kind
    const text=expression(nextKind,name,data.work,options,s.step,data.details?.trim()?data.details.split('\n'):[])
    commit(source=>replace(source,s.range,text))
  }
}
export function inspectEdge(edge,model,commit) {
  const describe=id=>esc(byId(model,id)?.text||id)
  panel.hidden=false
  panel.innerHTML=`<div class="heading">${icon('connect')}<h2>Connection</h2>${close}</div>
    <p>${describe(edge.from)} → ${describe(edge.to)}</p>
    ${edge.source.simple?`<form>
      ${field('Outcome','outcome',edge.outcome,'placeholder="yes, no, ok, failed…" pattern="[^{}]*"')}
      <small>Follow this path only for this result. Leave empty for the default path.</small>
      ${field('Label','label',edge.label,'placeholder="Optional description"')}
      <label class="check"><input name="dashed" type="checkbox" ${edge.dashed?'checked':''}> Dashed line</label>${end}</form>`:
      '<p>This connection shares a statement or has custom styling. Change it in Code.</p>'}
    ${button('locate','code','Find in code')}`
  const form=panel.querySelector('form')
  if (form) form.onsubmit=e=>{
    e.preventDefault()
    const {label,outcome,dashed}=Object.fromEntries(new FormData(form))
    commit(source=>replace(source,edge.source.line,connection(edge.from,edge.to,outcome.trim(),label,!!dashed)))
  }
}
