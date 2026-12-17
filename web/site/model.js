export const samples = {
  'release-pipeline.braki': `diagram[Release pipeline]

release = input("Release version", "1.0.0")
tests = run("Run tests", "npm test")
review = prompt("Review code", "Review the current changes for release \${release}. List any blockers.")
build = group[Build package](teal) {
  compile = run("Build assets", "npm run build")
  pack = run("Check package", "npm pack --dry-run")
  {compile} > {pack}
}
approve = ask("Ready to ship?", "Release \${release} ended checks. Review findings: \${review}")
ship = run("Deploy preview", "npm publish --dry-run")(deploy green)
revise = prompt("Request changes", "Draft a message to the team about these blockers: \${review}")(chat red)

{release} > {tests}
{release} > {review}
{release} > {compile}
{tests} > {approve}
{review} > {approve}
{pack} > {approve}
{approve:yes} > {ship}
{approve:no} > {revise}
`,
  'order-service.braki': `diagram[Order service](right)
client = app[Storefront]
gateway = api[Orders API]
orders = db[Orders | PostgreSQL]
jobs = queue[Events]
mail = worker[Send receipt]
{client} -POST> {gateway}
{gateway} > {orders}
{gateway} ~placed~> {jobs}
{jobs} > {mail}
`,
  'issue-triage.braki': `diagram[Issue triage]
issue = input("Issue title", "Unexpected login error")
bug = ask("Is this a bug?", "Classify \${issue}")
report = ask("Reproducible?", "Can you reproduce \${issue}?")
backlog = end[Backlog]
priority = end[Prioritize]
more = end[Ask for details]
{issue} > {bug}
{bug:yes} > {report}
{bug:no} > {backlog}
{report:yes} > {priority}
{report:no} > {more}
`,
}

export async function compiler(bytes) {
  const { instance: { exports: wasm } } = await WebAssembly.instantiate(bytes)
  const decoder = new TextDecoder(), encoder = new TextEncoder()
  const request = payload => {
    const data = encoder.encode(JSON.stringify(payload))
    const input = wasm.reserve(data.length)
    new Uint8Array(wasm.memory.buffer, input, data.length).set(data)
    const size = wasm.inspect_source()
    const output = wasm.reserve(size)
    return JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, output, size)))
  }
  const inspect=(name,source,files={})=>request({ name,source,files })
  inspect.catalog=request({catalog:true})
  return inspect
}

export const steps = ['input','prompt','claude','gpt','grok','run','ask']
export const basics = ['input','prompt','run','ask','group','note','node','end']
const names = {input:'Input', prompt:'AI agent', gpt:'Codex', claude:'Claude', grok:'Grok', run:'Script',
  ask:'Decision', group:'Sub-diagram', node:'Step', if:'Condition', db:'Database', api:'API', io:'I/O', ok:'Success', err:'Error'}
export const title = kind => names[kind] || kind[0]?.toUpperCase() + kind.slice(1)
export const artwork = node => node.file ? 'group' : node.source.looks.find(w => ['deploy','chat','db','terminal','email','test','ai','doc'].includes(w)) || node.kind
export const subtitle = node => node.file ? 'Embedded diagram' : node.source.details[0] || title(node.kind)
export const byId = (model, id) => model.nodes.find(n => n.id === id)
export const replace = (text, [start,end], value) => text.slice(0,start) + value + text.slice(end)
export const named = n => n && !n.id.startsWith('#')
export const ident = (name, nodes) => {
  const root = name.toLowerCase().replace(/[^a-z0-9_]+/g,'_').replace(/^[\d_]+|_+$/g, '') || 'block'
  let id = root
  for (let i=2; nodes.some(n => n.id === id); i++) id = root + i
  return id
}
export function quoted(value) {
  return '"' + value.replaceAll('\\','\\\\').replaceAll('\\\\${','\\${').replaceAll('"','\\"').replaceAll('\n','\\n') + '"'
}
export const label = text => /[\[\]|\n"\\]/.test(text) ? quoted(text) : text
export function expression(kind, name, work='', looks=[], executable=steps.includes(kind), details=[]) {
  const style = looks.length ? `(${looks.join(' ')})` : ''
  if (executable) return `${kind}(${quoted(name)}${work ? ', ' + quoted(work) : ''})${style}`
  return `${kind==='node'?'':kind}[${[name,...details].map(label).join(' | ')}]${style}`
}

export function append(source, model, scope, line) {
  const parent = byId(model,scope)
  if (!parent) return source.trimEnd() + '\n' + line + '\n'
  const end = parent.source.range[1]-1
  const indent = source.slice(0,parent.source.line[0]).split('\n').pop().match(/^\s*/)[0]
  return source.slice(0,end).trimEnd() + '\n' + line.split('\n').map(s=>indent+'  '+s).join('\n') + '\n' + indent + source.slice(end)
}
export function add(source, model, scope, kind) {
  const id = ident(kind,model.nodes)
  let value = expression(kind, title(kind), kind==='run'?'git status': '')
  if (kind==='group') {
    const a = ident(id+'_in',model.nodes), b = ident(id+'_out',model.nodes)
    value = `group[Sub-diagram] {\n  ${a} = start[Start]\n  ${b} = end[End]\n  {${a}} > {${b}}\n}`
  }
  return { id, source:append(source,model,scope,`${id} = ${value}`) }
}
export function connection(from, to, outcome='', text='', dashed=false) {
  const shaft = dashed ? '~' : '-'
  const arrow = text ? shaft + quoted(text) + (dashed?'~':'')+'>' : dashed ? '~>' : '>'
  return `{${from}${outcome?':'+outcome:''}} ${arrow} {${to}}`
}
export function removeRanges(text, ranges) {
  for (const [start,end] of ranges.sort((a,b)=>b[0]-a[0])) {
    const lineStart = text.lastIndexOf('\n',start-1)+1
    const rest = text.slice(end).match(/^[ \t]*\r?\n/)
    const whole = rest && !text.slice(lineStart,start).trim()
    text = replace(text,whole?[lineStart,end+rest[0].length]:[start,end],'')
  }
  return text
}

// Position hints are comments so older CLIs and agents can read the file unchanged.
const hint = /^\/\/ @position (\w+) (-?\d+) (-?\d+)[ \t]*\r?\n?/gm
export function positions(text) {
  return Object.fromEntries([...text.matchAll(hint)].map(([,id,x,y])=>[id,{x:+x,y:+y}]))
}
export function position(text, nodes, update={}) {
  const hints = {...positions(text), ...update}
  const kept = nodes.filter(n=>named(n) && hints[n.id]).map(n => {
    const {x,y} = hints[n.id]
    return `// @position ${n.id} ${Math.round(x)} ${Math.round(y)}`
  })
  return text.replace(hint,'').trimEnd() + '\n' + (kept.length?'\n'+kept.join('\n')+'\n':'')
}

export function view(model, scope) {
  const lookup = new Map(model.nodes.map(n=>[n.id,n]))
  function ancestor(id) {
    let node = lookup.get(id)
    while (node && node.id !== scope) {
      const parent = lookup.get(node.group)
      if ((parent?.id ?? null) === scope && node.kind !== 'layout') return node.id
      if (parent?.kind === 'layout') {
        let top = parent
        while (top?.kind === 'layout') top = lookup.get(top.group)
        if ((top?.id ?? null) === scope && node.kind !== 'layout') return node.id
      }
      node = parent
    }
  }
  const nodes = model.nodes.filter(n => ancestor(n.id) === n.id).sort((a,b)=>a.source.range[0]-b.source.range[0])
  const edges = []
  for (const [index,edge] of model.edges.entries()) {
    const a = ancestor(edge.from), b = ancestor(edge.to)
    if (a && b && (a!==b || edge.from===a && edge.to===b)) edges.push({...edge,a,b,index})
  }
  return {nodes,edges}
}

export const W = 226, H = 82
export function layout(graph, direction, hints={}) {
  const {nodes,edges} = graph
  const rank = new Map()
  const pending = new Set(nodes.map(n=>n.id))
  // Break cycles in source order, then center each row independently.
  while (pending.size) {
    const ready = [...pending].filter(id=>!edges.some(e=>e.b===id && pending.has(e.a)))
    if (!ready.length) ready.push(pending.values().next().value)
    for (const id of ready) {
      const parents = edges.filter(e=>e.b===id && rank.has(e.a)).map(e=>rank.get(e.a)+1)
      rank.set(id,Math.max(0,...parents))
      pending.delete(id)
    }
  }
  const horizontal = ['Right','Left'].includes(direction)
  const sign = ['Up','Left'].includes(direction) ? -1 : 1
  const points = {}
  const rows = new Map()
  for (const node of nodes) {
    const level = rank.get(node.id)
    if (!rows.has(level)) rows.set(level,[])
    rows.get(level).push(node.id)
  }
  for (const [level,row] of rows) row.forEach((id,i)=>{
    const across = (i-(row.length-1)/2) * (horizontal ? H+70 : W+78)
    const down = level * (horizontal ? W+105 : H+90) * sign
    points[id] = hints[id] || (horizontal ? {x:down,y:across} : {x:across,y:down})
  })
  return points
}
export function bounds(points) {
  const all = Object.values(points)
  if (!all.length) return {x:0,y:0,w:W,h:H}
  const xs = all.map(p=>p.x), ys = all.map(p=>p.y)
  const x = Math.min(...xs), y = Math.min(...ys)
  return {x,y,w:Math.max(...xs)-x+W,h:Math.max(...ys)-y+H}
}
