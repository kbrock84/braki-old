import { $, $$, decorate, icon, button, esc, menu, modal, toast, download } from './ui.js'
import { add, append, byId, compiler, connection, ident, label, named, position, quoted, removeRanges,
  replace, samples, title, basics, view, W, H } from './model.js'
import { sprite, registerIcons } from './art.js'
import { canvas } from './canvas.js'
import { inspectNode, inspectEdge } from './inspect.js'
import { openDrafts, draft, bridge, fileName, unique, save } from './storage.js'
import { docs, keys } from './docs.js'
import { themes, themeName } from './themes.js'
import { recolor } from './color.js'

decorate()
const dialog=$('#modal'), editor=$('#source'), sidebar=$('#sidebar'), inspector=$('#inspector')
const small=()=>matchMedia('(max-width: 850px)').matches
let types, compile, browser, cli, folder='', disk=[], file, model, scope=null, selected, edge, code=false
let placement, saveTimer, lastInput=0, polling=false, running=false, online=false
const board=canvas({select,edge:selectEdge,add:addBlock,connect,open:openNode,deselect,browse,
  refresh:()=>render(),position:points=>change(position(file.source,model.nodes,points))})
const files=()=>[...browser.files,...disk]
const workspace=()=>file.disk ? disk : browser.files
const fileTitle=f=>f===file&&model?.title || f.source.match(/^\s*diagram\[([^\]\n]+)\]/m)?.[1] || f.name.slice(0,-6)
const store=f=>f.disk?cli:browser
const sourceMap=f=>Object.fromEntries((f.disk?disk:browser.files).map(d=>[d.name,d.source]))
const inspect=text=>compile(file.name,text,{...sourceMap(file),[file.name]:text})
function remember(key,value) {try {localStorage.setItem(key,value)} catch {}}
function recall(key) {try {return localStorage.getItem(key)} catch {}}
function theme(dark) {
  document.documentElement.dataset.theme=dark?'dark':'light'
  $('[data-action="theme"]').innerHTML=icon(dark?'sun':'moon')
  remember('theme',dark?'dark':'light')
}
theme(recall('theme')==='dark' || (!recall('theme') && matchMedia('(prefers-color-scheme:dark)').matches))
document.documentElement.dataset.style=Object.hasOwn(themes,recall('style'))?recall('style'):'modern'
function style(value,preview=false) {
  if (!preview) remember('style',value)
  document.documentElement.dataset.style=value
  library()
  deselect()
  render()
}
function appearance(el) {
  const current=themeName()
  const items=Object.entries(themes).map(([key,[name,bg,fg]])=>
    `<button data-style-choice="${key}" class="${key===current?'chosen':''}">
     <svg width="27" height="21" viewBox="0 0 27 21"><rect x=".5" y=".5" width="26" height="20" rx="5" fill="${bg}" stroke="var(--border)"/>
     <path d="M5 7h8v7h9" fill="none" stroke="${fg}" stroke-width="1.5"/><g fill="${fg}"><circle cx="6" cy="7" r="3"/><circle cx="21" cy="14" r="3"/></g></svg>
     ${name} ${key===current?icon('check',15):''}</button>`).join('')
  menu(el, '<small>Diagram style</small>'+items+'<small>Color mode</small>'+button('light','sun','Light')+button('dark','moon','Dark'))
  for (const choice of $$('[data-style-choice]')) {
    choice.onpointerenter=e=>{if(e.pointerType==='mouse') style(choice.dataset.styleChoice,true)}
    choice.onpointerleave=()=>{if (!$('#menu').hidden) style(current,true)}
  }
}

function status() {
  if (!file) return
  const state=file.error?'Save failed':file.changes!==file.savedChanges?'Saving…':file.disk?'On disk':browser.offline?'In memory':'Saved locally'
  $('#saved').innerHTML=icon(file.error?'warn':'saved')+'<span>'+state+'</span>'
  $('#saved').title=file.error||state+' · '+file.name
  $('#saved').classList.toggle('danger',!!file.error || !!browser.offline&&!file.disk)
  $('#cli').innerHTML=icon('terminal',19)+`<span>${cli?esc(folder):'Connect CLI'}</span>`+
    (cli?`<small>${online?'Connected':'Offline'}</small>`:icon('right',15))
  $('[data-action=run]').innerHTML=icon('play',16)+`<span>${running?'Running':'Run'}</span>`
}
function saveNow(f=file) {
  if (f.changes===f.savedChanges || f.error) return f.writing
  return save(f,store(f),status)
}
function touched() {
  file.changes++
  clearTimeout(saveTimer)
  const current=file
  if (file.disk) saveTimer=setTimeout(()=>saveNow(current),320)
  else saveNow(file)
  status()
}
function entry(f) {
  const current=f===file, index=files().indexOf(f)
  let html=`<button class="diagram ${current&&!scope?'chosen':''}" data-file="${index}" title="${esc(f.name)}">
    ${icon('flow',17)}<span>${esc(fileTitle(f))}</span>${current?icon('more',16):''}</button>`
  if (current && model.valid) {
    for (const n of model.nodes.filter(n=>n.kind==='group'||n.file)) {
      html+=`<button class="child ${scope===n.id?'chosen':''}" data-open="${esc(n.id)}">${icon('layers',15)}<span>${esc(n.text)}</span></button>`
    }
  }
  return html
}
function tree() {
  $('#diagrams').innerHTML=(cli?`<small>CLI · ${esc(folder)}</small>`+disk.map(entry).join('')+'<small>Browser</small>':'')+
    browser.files.map(entry).join('')
  $('#name').innerHTML=`<span>${esc(fileTitle(file))}</span>${icon('chevron',15)}`
  document.title=fileTitle(file)+' · braki'
  $('#filename').textContent=file.name
  status()
}
function setFile(f) {
  if (file) saveNow(file)
  file=f; scope=null; lastInput=0
  if (!file.disk) remember('diagram',file.name)
  editor.scrollTop=editor.scrollLeft=0
  board.setTool('select')
  deselect()
  render(true)
  if (small()) sidebar.hidden=true
}
function navigate(id) {
  deselect()
  scope=id
  board.setTool('select')
  render(true)
  if (small()) sidebar.hidden=true
}
function toggleCode(value) {
  code=value
  $('#code').hidden=!code
  $('[data-action=canvas]').classList.toggle('active',!code)
  $('[data-action=code]').classList.toggle('active',code)
  document.body.classList.toggle('coding',code)
  deselect()
  if (small()) sidebar.hidden=true
  if (value) editor.focus()
}
function render(reset=false) {
  if (editor.value!==file.source) editor.value=file.source
  $('#lines').textContent=file.source.split('\n').map((_,i)=>i+1).join('\n')
  $('#lines').scrollTop=editor.scrollTop
  model=inspect(file.source)
  if (!byId(model,scope) || !model.valid) scope=null
  tree()
  $('[data-action=undo]').disabled=!file.undo.length
  $('[data-action=redo]').disabled=!file.redo.length
  const problems=$('#problems')
  problems.hidden=!model.issues.length
  problems.innerHTML=icon('warn',16)+model.issues.length+' issue'+(model.issues.length===1?'':'s')
  $('#issues').innerHTML=model.issues.map((d,i)=>`<button class="issue ${d.error?'danger':''}" data-issue="${i}">${esc(d.file)} L${d.line} · ${esc(d.message)} ${esc(d.hint)}</button>`).join('')
  const crumbs=[]
  for(let n=byId(model,scope);n;n=byId(model,n.group)) {
    if (n.kind==='group') crumbs.unshift(icon('right',15)+`<button data-open="${n.id}">${esc(n.text)}</button>`)
  }
  $('#crumbs').innerHTML=scope?button('root','flow',fileTitle(file))+crumbs.join(''):''
  board.draw(model.valid?model:{...model,nodes:[],edges:[]},scope,file.source,reset)
}
function change(text,reset=false,typing=false,keepSelection=false) {
  if (text===file.source) return
  if (!typing || Date.now()-lastInput>700) {
    file.undo.push(file.source)
    if (file.undo.length>100) file.undo.shift()
  }
  lastInput=typing?Date.now():0
  file.redo=[]
  file.source=text
  touched()
  if (!keepSelection) deselect()
  render(reset)
}
function historyMove(from,to) {
  if (!file[from].length) return
  file[to].push(file.source)
  file.source=file[from].pop()
  lastInput=0
  deselect()
  touched()
  render(true)
}
editor.oninput=()=>change(editor.value,true,true)
editor.onscroll=()=>$('#lines').scrollTop=editor.scrollTop
function locate(range) {
  toggleCode(true)
  const [a,b]=range||[0,0]
  editor.setSelectionRange(a,b)
  editor.scrollTop=Math.max(0,(file.source.slice(0,a).split('\n').length-4)*23)
}
function goIssue(i) {
  const d=model.issues[i], f=workspace().find(f=>f.name===d.file)
  if (f && file!==f) setFile(f)
  const lines=file.source.split('\n'), start=lines.slice(0,d.line-1).join('\n').length+(d.line>1?1:0)
  locate([start,start+(lines[d.line-1]?.length||0)])
}

function deselect() {
  selected=edge=null
  inspector.hidden=true
  inspector.classList.remove('left')
  for(const el of $$('.selected')) el.classList.remove('selected')
}
function commit(edit) {
  const next=edit(file.source), check=inspect(next)
  if (!check.valid) {
    const problem=check.issues.find(d=>d.error)
    const msg=[problem.message,problem.hint].filter(Boolean).join('. ')
    if (!inspector.hidden && $('.formError')) $('.formError').textContent=msg
    else toast(msg)
    return false
  }
  change(next)
  deselect()
  return true
}
function select(id,focus=false) {
  deselect()
  selected=byId(model,id)
  if (!selected) return
  const card=$$('.card').find(el=>el.dataset.id===id)
  card?.classList.add('selected')
  // Keep the second click on the block, even at the edge of the canvas.
  inspector.classList.toggle('left',card?.getBoundingClientRect().right>innerWidth-320)
  inspectNode(selected,model,types,commit,(node,value)=>{
    const next=recolor(file.source,node,value)
    const check=inspect(next)
    if (!check.valid) return toast(check.issues.find(d=>d.error).message)
    change(next,false,false,true)
    selected=byId(model,node.id)
    $$('.card').find(el=>el.dataset.id===id)?.classList.add('selected')
    return selected
  })
  if (focus) inspector.querySelector('[name=label]').select()
}
function selectEdge(index) {
  deselect()
  edge=model.edges[index]
  $(`[data-edge="${index}"]`)?.classList.add('selected')
  inspectEdge(edge,model,commit)
}
function openNode(id) {
  const n=byId(model,id)
  if (n.kind==='group') return navigate(id)
  if (n.file) return setFile(workspace().find(f=>f.name===n.file))
  select(id,true)
}
function remove() {
  if (edge) {
    if (!edge.source.simple) return locate(edge.source.line)
    commit(text=>removeRanges(text,[edge.source.line]))
  } else if (selected) {
    const n=selected
    if (!n.source.alone) {locate(n.source.line);return toast('Edit this shared statement in Code.')}
    const [a,b]=n.source.line
    const removed=model.nodes.filter(m=>m.source.range[0]>=a && m.source.range[1]<=b)
    const attached=model.edges.filter(e=>removed.some(m=>e.from===m.id || e.to===m.id) && (e.source.line[0]<a || e.source.line[1]>b))
    if (attached.some(e=>!e.source.simple)) {locate(n.source.line);return toast('Remove the shared connections in Code first.')}
    const ranges=[n.source.line,...attached.map(e=>e.source.line)]
    commit(text=>position(removeRanges(text,ranges),model.nodes.filter(m=>!removed.includes(m))))
  }
}
function connect(a,b) {
  function end(id,output) {
    const n=byId(model,id)
    if (n.kind!=='group') return n
    const {nodes}=view(model,id)
    const next=output?nodes.at(-1):nodes[0]
    return next && end(next.id,output)
  }
  const from=end(a,true), to=end(b,false)
  if (!named(from)||!named(to)) return toast('Name both blocks in Code first.')
  if (model.edges.some(e=>e.from===from.id&&e.to===to.id)) return toast('These blocks are already connected.')
  const choices=['yes','no']
  const outgoing=model.edges.filter(e=>e.from===from.id)
  const outcome=from.kind==='ask'?choices.find(s=>!outgoing.some(e=>e.outcome===s))||'':''
  const line=connection(from.id,to.id,outcome)
  if (commit(text=>append(text,model,scope,line))) {
    const index=model.edges.findIndex(e=>e.from===from.id&&e.to===to.id)
    if(index>=0) selectEdge(index)
  }
}

function addBlock(kind,point) {
  if (!types.includes(kind)) return
  if (!model.valid) return toggleCode(true)
  if (small()) {sidebar.hidden=true;toggleCode(false)}
  const result=add(file.source,model,scope,kind)
  let next=result.source
  if (point) {
    const update={...board.points,[result.id]:{x:point.x-W/2,y:point.y-H/2}}
    next=position(next,[...model.nodes,{id:result.id}],update)
  }
  if (!inspect(next).valid) return toast('Check the diagram source before adding this block.')
  change(next,!point)
  board.reveal(result.id)
  select(result.id,true)
}
function blocks(query,all) {
  const q=query.toLowerCase().trim()
  const items=(q||all?types:basics).filter(t=>(title(t)+' '+t).toLowerCase().includes(q))
  return items.map(t=>`<button draggable="true" data-kind="${t}" title="Add ${title(t)}">${sprite(t,32)}<span>${esc(title(t))}</span></button>`).join('')||'<small>No matching blocks</small>'
}
function library() {
  const value=$('#search').value
  $('#blocks').innerHTML=blocks(value,false)+(!value?button('browse','plus','More blocks','moreBlocks'):'')
}
function browse(point) {
  placement=point
  modal('Add a block',`<label class="search">${icon('search')}<input autofocus type="search" id="filter" placeholder="Find a block…" aria-label="Find a block"></label><div id="all">${blocks('',true)}</div>`,'catalog')
  $('#filter').oninput=e=>$('#all').innerHTML=blocks(e.target.value,true)
}
document.ondragstart=e=>{
  const kind=e.target.closest('[data-kind]')?.dataset.kind
  if(kind) e.dataTransfer.setData('application/braki',kind)
}
$('#search').oninput=library

function create(name,source,onDisk=false) {
  const list=onDisk?disk:browser.files
  const f=draft(unique(name,list),source,null,onDisk)
  list.unshift(f)
  setFile(f)
  touched()
  return f
}
function nameDialog(mode) {
  const adding=mode==='new', rename=mode==='rename'
  const initial=adding?'Untitled diagram':fileTitle(file)+(rename?'':' copy')
  modal(adding?'New diagram':rename?'Rename diagram':'Duplicate diagram',
    `<form id="naming"><label>Diagram name<input autofocus name="name" maxlength="100" value="${esc(initial)}" required></label>
      ${adding?`<label>Start with<select name="template"><option value="">Blank canvas</option>${Object.entries(samples).map(([name,source])=>`<option value="${name}">${esc(fileTitle({name,source}))}</option>`).join('')}</select></label>`:''}
      ${rename?'<small>The file name stays the same so links keep working.</small>':cli?`<label class="check"><input name="disk" type="checkbox" ${file.disk?'checked':''}> Save to ${esc(folder)} with CLI</label>`:''}
      <footer><button class="primary">${rename?'Rename':'Create diagram'}</button></footer></form>`)
  $('#naming input').select()
  $('#naming').onsubmit=e=>{
    e.preventDefault()
    const data=Object.fromEntries(new FormData(e.target))
    const name=data.name.trim()
    if (!name) return
    const text=adding?samples[data.template]||'':file.source
    const range=adding?inspect(text).titleRange:model.titleRange
    const value=range && text[range[0]-1]==='"'?quoted(name).slice(1,-1):label(name)
    const source=range?replace(text,range,value):`diagram[${label(name)}]\n\n`+text
    dialog.close()
    if (rename) change(source)
    else create(fileName(name),source,!!data.disk)
  }
}
function embed() {
  const others=workspace().filter(f=>f!==file)
  modal('Embed a diagram','<p>Choose a drawing from this workspace. Its steps stay separate from the active workflow.</p>'+
    (others.map((f,i)=>button('embed-'+i,'layers',fileTitle(f),'wide border')).join('')||'<p>Create or import another file first.</p>'))
  for (const [i,el] of $$('#modal .wide').entries()) el.onclick=()=>{
    const part=others[i], id=ident(fileTitle(part),model.nodes)
    const type=ident(id+'_diagram',model.nodes)
    dialog.close()
    if (commit(text=>append(text,model,scope,`${type} = open(${quoted('./'+part.name)})\n${id} = ${type}[${label(fileTitle(part))}]`))) board.fit()
  }
}
$('#picker').onchange=async e=>{
  const picked=[...e.target.files]
  e.target.value=''
  for (const item of picked) {
    if (!item.name.endsWith('.braki') || item.size>524288) {toast('Choose a .braki file up to 512 KiB.');continue}
    create(item.name,await item.text())
  }
}

function storage() {
  modal(file.error?'Save interrupted':'Where this lives',`<p>${esc(file.name)} · ${file.disk?esc(folder):'Browser'}</p>
    <p>${esc(file.error || (file.disk?'Changes save to the connected folder. Agent edits appear here automatically.':
      browser.offline?'Persistent browser storage is unavailable. Export a file before closing this tab.':
      'This draft saves automatically in this browser. Clearing site data will remove it. Export a file for a permanent copy.'))}</p>
    ${file.error?button('recover','copy','Keep as a new browser draft','wide border'):''}
    ${button('download','download','Download .braki','wide border')}
    ${!file.disk?cli?button('toDisk','terminal','Save copy to CLI','wide border'):button('connect','terminal','Connect CLI','wide border'):''}
    ${button('storageDocs','book','Storage and agents','wide')}`)
}
function connectionDialog() {
  if (cli) {
    modal('Braki CLI',`<p>${online?'Connected to':'Lost connection to'} <strong>${esc(folder)}</strong>. Only .braki files in this folder are shared.</p>
    ${!file.disk?button('toDisk','copy','Save copy to CLI','wide border'):''}
    ${button('disconnect','plug','Disconnect this tab','wide border')}
    <small>Stop braki edit in the terminal to revoke the link for every tab.</small>`)
    return
  }
  modal('Connect CLI',`<p>Work on the same .braki files as your agent and launch workflows on this machine.</p>
    <p>In your project folder, run</p><pre>braki edit</pre>
    <p>This opens a connected tab. To stay here, paste its terminal link below.</p>
    <form id="pair"><label>Private link from the terminal<input autofocus type="password" name="link" required autocomplete="off" placeholder="Paste the link here"></label>
    <small>This tab can read and save .braki files in that folder. Runs open separately for approval.</small>
    <div class="formError"></div>
    <footer><button type="button" data-action="storageDocs">Setup guide</button><button class="primary">Connect</button></footer></form>`)
  $('#pair').onsubmit=async e=>{
    e.preventDefault()
    const link=e.target.elements.link.value
    try {
      await pair(link,false)
      dialog.close()
      if (!file.disk) storage()
    } catch (err) {e.target.querySelector('.formError').textContent=err.message}
  }
}
async function pair(link,open) {
  const session=bridge(link), data=await session.list([])
  cli=session; folder=data.folder; online=true
  disk=data.files.map(f=>draft(f.name,f.source,f.version,true)).sort((a,b)=>a.name.localeCompare(b.name))
  running=data.running
  try {sessionStorage.setItem('cli',link)} catch {}
  if (open && disk.length) setFile(disk[0])
  else tree()
  toast('Connected to '+folder)
}
async function poll() {
  if (!cli || polling || document.hidden) return
  const session=cli, snapshot=disk.map(f=>({...f}))
  polling=true
  try {
    const data=await session.list(snapshot)
    if (session!==cli) return
    online=true
    if (running&&!data.running) toast(data.result?'Workflow finished':'Run stopped. Check the CLI terminal for details.',6000)
    running=data.running
    let changed=false,refresh=false
    for (const row of data.files) {
      const f=disk.find(item=>item.name===row.name)
      if (!f) {disk.push(draft(row.name,row.source,row.version,true));changed=true;continue}
      if (f.writing || f.version!==snapshot.find(s=>s.name===row.name)?.version || f.version===row.version) continue
      if (f===file && !inspector.hidden) continue
      if (f.changes!==f.savedChanges) {
        f.error='Changed on disk. Keep a copy of your edits before reconnecting.'
        continue
      }
      f.undo.push(f.source)
      f.redo=[]
      f.error=''
      f.source=f.saved=row.source
      f.version=row.version
      changed=true
      if (f===file) {toast('Updated from disk');refresh=true}
    }
    for (const f of disk) {
      if (snapshot.some(s=>s.name===f.name && s.version && s.version===f.version) &&
          !data.files.some(r=>r.name===f.name)) f.error='File missing or inaccessible on disk. Save a copy to recover it.'
    }
    if (refresh || changed&&file.disk&&file.source.includes('open(')) render(true)
    else if (changed) tree()
  } catch { if(session===cli) online=false }
  finally { polling=false;status() }
}
async function disconnect() {
  await Promise.all(disk.map(saveNow))
  const unsaved=disk.filter(f=>f.error && f.changes!==f.savedChanges)
  cli=null; disk=[]; online=running=false
  try {sessionStorage.removeItem('cli')}catch{}
  if (file.disk) setFile(browser.files[0])
  for (const f of unsaved) create(f.name,f.source)
  tree()
  if (unsaved.length) toast('Unsaved files kept as browser drafts.')
}
async function toDisk() {
  const f=create(fileName(file.name),file.source,true)
  await saveNow(f)
  if (f.error) return storage()
  toast('Saved '+f.name+' in '+folder)
}
function run() {
  if (running) return modal('Workflow in progress','<p>Open the live page to approve, answer questions or stop. Its private link is in your CLI terminal.</p>')
  if (!model.runnable) {
    return modal('Check workflow',`<p>${model.hasSteps?'Resolve these issues before running.':'Add an AI agent, Decision or Script block to make this drawing runnable.'}</p>
      ${model.issues.filter(d=>d.error).map(d=>`<p>Line ${d.line} · ${esc(d.message)} ${esc(d.hint)}</p>`).join('')}
      ${button('code','code','Open code','border')} ${button('runDocs','book','Run guide')}`)
  }
  const plan=model.nodes.filter(n=>n.source.step).map(n=>`<div class="step">${sprite(n.kind)}<div><b>${esc(n.text)}</b><small>${esc(title(n.kind))} ${esc(n.source.looks.join(' '))}</small>
    ${n.source.work?`<code>${esc(n.source.work)}</code>`:''}</div></div>`).join('')
  modal('Run '+fileTitle(file),`<p>${file.disk?`The CLI will open a separate live page for approval in ${esc(folder)}.`:
    'Run from a local folder with the Braki CLI. Your browser draft stays here.'}</p>
    <div class="plan">${plan}</div><small>Review the complete plan in the live page before starting. Scripts run with your permissions.</small>
    <footer>${button('runDocs','book','Run guide')}
    ${!cli?button('connect','terminal','Connect CLI','primary'):file.disk?button('launch','play','Open live run','primary'):button('saveRun','copy','Save copy to CLI','primary')}</footer>`)
}
async function launch() {
  await saveNow()
  if (file.error) return storage()
  if (!file.disk || !model.runnable) return run()
  const current=file
  const {opens}=await cli.run(current.name,current.version)
  running=true
  status()
  if (opens) toast('Check the live page or CLI terminal for the plan.',6000)
  else modal('Review in the live page','<p>Your CLI is running with --no-open. Follow the private live link in your terminal to approve this run.</p>')
}
function fileMenu(el) {
  menu(el,button('rename','edit','Rename diagram')+button('duplicate','copy','Duplicate')+
    button('embed','layers','Embed diagram')+button('storage','saved','Storage details')+
    (cli&&!file.disk?button('toDisk','terminal','Save copy to CLI'):'')+
    (!file.disk?button('delete','trash','Delete draft','danger'):''))
}
function exportMenu(el) {
  menu(el,button('download','download','Braki source (.braki)')+button('art','canvas','Canvas SVG')+
    button('svg','code','Braki SVG')+button('copy','copy','Copy source'))
}
function svg(name,content) {
  if(!content || !model.valid) return toast('Resolve diagram errors before exporting.')
  download(file.name.slice(0,-6)+name+'.svg',content,'image/svg+xml')
}
function preview() {
  if (!model.svg) return actions.issues()
  const url=URL.createObjectURL(new Blob([model.svg],{type:'image/svg+xml'}))
  modal('Braki SVG',`<img class="preview" alt="Rendered diagram" src="${url}">`,'previewDialog')
  dialog.addEventListener('close',()=>URL.revokeObjectURL(url),{once:true})
}

const actions={
  appearance,light:()=>theme(false),dark:()=>theme(true),
  sidebar:()=>sidebar.hidden=!sidebar.hidden,
  canvas:()=>toggleCode(false),code:()=>toggleCode(true),
  theme:()=>theme(document.documentElement.dataset.theme!=='dark'),
  file:fileMenu,export:exportMenu,storage,preview,
  import:()=>$('#picker').click(),new:()=>nameDialog('new'),rename:()=>nameDialog('rename'),duplicate:()=>nameDialog('duplicate'),
  embed,delete:()=>modal('Delete browser draft?',`<p>${esc(file.name)} will be removed from this browser.</p><footer>${button('close','','Cancel')}${button('confirmDelete','trash','Delete','danger border')}</footer>`),
  confirmDelete:async()=>{
    await saveNow()
    await browser.write(file.name,null,file.version)
    browser.files=browser.files.filter(f=>f!==file)
    if(browser.files.length) setFile(browser.files[0])
    else create('untitled.braki','diagram[Untitled]\n')
  },
  recover:()=>create(file.name,file.source),
  download:()=>download(file.name,file.source,'text/plain'),
  svg:()=>svg('',model.svg),art:()=>svg('-canvas',board.image()),
  copy:async()=>{await navigator.clipboard.writeText(file.source);toast('Source copied')},
  undo:()=>historyMove('undo','redo'),redo:()=>historyMove('redo','undo'),
  root:()=>navigate(null),arrange:()=>{
    const clear=Object.fromEntries(board.graph.nodes.map(n=>[n.id,null]))
    change(position(file.source,model.nodes,clear),true)
    board.fit()
    toast('Layout arranged')
  },
  browse:()=>browse(),keys:()=>modal('Keyboard shortcuts',keys()),
  fit:board.fit,in:()=>board.zoom(1.18),out:()=>board.zoom(1/1.18),actual:()=>board.zoom(0),
  docs:()=>docs(),storageDocs:()=>docs('Storage and agents'),runDocs:()=>docs('Running workflows'),
  connect:connectionDialog,disconnect,toDisk,saveRun:async()=>{await toDisk();if(!file.error)run()},
  run,launch,close:()=>deselect(),open:()=>openNode(selected.id),remove,
  locate:()=>locate((selected||edge)?.source.line),
  link:()=>{board.setTool('link',selected.id);deselect()},
  issues:()=>goIssue(Math.max(0,model.issues.findIndex(d=>d.error))),
}
window.addEventListener('click',async e=>{
  const el=e.target.closest('button')
  $('#menu').hidden=true
  if (!el || !file) return
  const d=el.dataset
  if (d.styleChoice) style(d.styleChoice)
  else if (d.kind) {
    const point=dialog.open?placement:null
    dialog.close()
    addBlock(d.kind,point)
  } else if (d.file!==undefined) {
    if (e.target.closest('svg:last-child') && files()[+d.file]===file) fileMenu(el)
    else setFile(files()[+d.file])
  } else if (d.open) openNode(d.open)
  else if (d.issue!==undefined) goIssue(+d.issue)
  else if (d.tool) {deselect();board.setTool(d.tool)}
  else if (d.action) {
    if (d.action==='close' && dialog.open) return dialog.close()
    if (dialog.open) dialog.close()
    try {await actions[d.action]?.(el)} catch(error) {modal('Could not complete action',`<p>${esc(error.message)}</p>`)}
  }
})
dialog.addEventListener('click',e=>{if (e.target===dialog && !dialog.matches(':hover')) dialog.close()})
window.addEventListener('keydown',e=>{
  if (!file || dialog.open) return
  const key=e.key.toLowerCase(),mod=e.ctrlKey||e.metaKey
  if (key==='escape') {
    if (!$('#menu').hidden) {
      $('#menu').hidden=true
      style(recall('style')||'modern',true)
    }
    else if (!inspector.hidden) deselect()
    else if (code) toggleCode(false)
    else if (scope && $('#board').dataset.tool==='select') navigate(byId(model,scope).group)
    else board.setTool('select')
    return
  }
  if (mod && key==='s') {e.preventDefault();saveNow();return}
  if (e.target.matches('input,textarea,select') && e.target!==editor) return
  if (mod && ['z','y'].includes(key)) {
    e.preventDefault()
    return key==='y'||e.shiftKey?actions.redo():actions.undo()
  }
  if (mod || e.altKey || e.target===editor) return
  const action={b:'browse',f:'fit','+':'in','=':'in','-':'out','?':'keys',delete:'remove',backspace:'remove'}[key]
  const tool={v:'select',h:'hand',c:'link',t:'text',n:'note'}[key]
  if (action) {e.preventDefault();actions[action]()}
  if (tool) {e.preventDefault();board.setTool(tool)}
  if (key==='/' ) {e.preventDefault();sidebar.hidden=false;$('#search').focus()}
  if (key==='enter'&&selected) {e.preventDefault();openNode(selected.id)}
})
window.onbeforeunload=e=>{
  if (file && files().some(f=>f.changes!==f.savedChanges)) {e.preventDefault();e.returnValue=true}
}
async function init() {
  const link=location.hash.match(/^#connect=(.+)$/)?.[1]
  if(link) history.replaceState(null,'',location.pathname)
  compile=await compiler(await fetch('braki.wasm').then(r=>r.arrayBuffer()))
  const {types:builtins,icons}=compile.catalog
  registerIcons(icons)
  types=[...new Set([...basics,...builtins.split('\n').map(line=>line.match(/^(\w+)\s*=/)?.[1]).filter(t=>t&&t!=='edge')])]
  library()
  try {browser=await openDrafts()} catch {
    browser={files:Object.entries(samples).map(([name,text])=>draft(name,text)),offline:true,write:async()=>{throw Error('Browser storage unavailable. Download your draft.')}}
  }
  sidebar.hidden=small()
  if (!browser.files.length) create('untitled.braki','diagram[Untitled]\n')
  else setFile(browser.files.find(f=>f.name===(recall('diagram')||'release-pipeline.braki')) || browser.files[0])
  let previous
  try {previous=sessionStorage.getItem('cli')}catch{}
  if (link || previous) {
    try {await pair(link||previous,true)} catch (e) {toast(e.message,6000)}
  }
  if (location.hash==='#docs') docs()
  setInterval(poll,2000)
  window.addEventListener('focus',poll)
}
init().catch(e=>modal('Could not open the editor',`<p>${esc(e.message)}</p><p>Refresh the page to try again.</p>`))
