import { $, $$, esc, toast, button } from './ui.js'
import { pixels } from './art.js'
import { W, H, bounds, view, layout, positions, named } from './model.js'
import { artworkFile, block, minimap, wires } from './drawing.js'

const board=$('#board')
const point = (x,y) => ({x,y})
const distance = (a,b) => Math.hypot(a.x-b.x,a.y-b.y)

export function canvas(actions) {
  let graph, points, direction
  let x=0,y=0,scale=1,tool='select',first=null,gesture,space=false
  const touches = new Map()
  const screen = event => {
    const r=board.getBoundingClientRect()
    return point(event.clientX-r.left,event.clientY-r.top)
  }
  const inside = p => point((p.x-x)/scale,(p.y-y)/scale)
  const center = () => point(board.clientWidth/2,board.clientHeight/2)
  const world = $('#world')
  function transform() {
    world.style.transform=`translate(${x}px,${y}px) scale(${scale})`
    board.style.backgroundPosition=`${x}px ${y}px`
    const step=20*scale*(scale<0.55?2:1)
    board.style.backgroundSize=`${step}px ${step}px`
    $('#scale').textContent=Math.round(scale*100)+'%'
    $('#map').innerHTML=minimap(graph,points,bounds(points),{
      ...inside(point(0,0)),w:board.clientWidth/scale,h:board.clientHeight/scale
    })
  }
  function focus(p) {
    x=Math.round(center().x-p.x*scale)
    y=Math.round(center().y-p.y*scale)
    transform()
  }
  function fit() {
    if (!graph || !board.clientWidth) return
    const b=bounds(points)
    scale=Math.min(1,(board.clientWidth-55)/b.w,Math.max(100,board.clientHeight-155)/b.h)
    focus(point(b.x+b.w/2,b.y+b.h/2+7))
  }
  function zoom(value,at=center()) {
    const p=inside(at)
    scale=Math.max(0.1,Math.min(2.5,value))
    x=at.x-p.x*scale; y=at.y-p.y*scale
    transform()
  }
  function renderEdges() {
    $('#wires').innerHTML=wires(graph,points,direction)
  }
  function setTool(value,source=null) {
    first=source
    tool=value
    board.dataset.tool=value
    for (const el of $$('[data-tool]')) el.classList.toggle('active',el.dataset.tool===value)
    for (const el of $$('.card')) el.classList.toggle('linking',el.dataset.id===source)
    if (tool==='link') toast(first?'Choose a destination block':'Choose the first block')
    if (['text','note'].includes(tool)) toast(`Click the canvas to add a ${tool}`)
  }
  function draw(model,scope,source,reset) {
    graph=view(model,scope)
    direction=model.direction
    points=layout(graph,direction,positions(source))
    $('#cards').innerHTML=graph.nodes.map(n=>{
      const p=points[n.id]
      return `<div class="card" data-id="${esc(n.id)}" style="left:${p.x}px;top:${p.y}px">
        <button class="face" aria-label="${esc(n.text)}" title="${esc(n.text)}${n.kind==='group'||n.file?' · Double-click to open':''}">
          <svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">${block(n)}</svg>
        </button>
        <button class="port" aria-label="Connect from ${esc(n.text)}" title="Drag to connect or click to choose a block">+</button>
      </div>`
    }).join('')
    renderEdges()
    $('#empty').hidden=!!graph.nodes.length
    $('#empty').innerHTML= model.valid ? `<img src="${pixels()?'bot':'mark'}.svg" width="52" alt=""><h2>What happens first?</h2>${button('browse','plus','Add a block','border')}`
      : `<h2>Check the diagram source</h2>${button('code','code','Open code','border')}`
    if (reset) fit()
    else transform()
  }
  const atId = el => el?.closest('.card')?.dataset.id
  board.onwheel=e=>{
    e.preventDefault()
    zoom(scale*Math.exp(-e.deltaY*0.0016),screen(e))
  }
  board.onpointerdown=e=>{
    if (e.target.closest('.bar,#map,#empty,#problems,#crumbs') || !graph || e.button===2) return
    const start=screen(e), id=atId(e.target)
    const el=e.target.closest('.card')
    const edge=e.target.closest('[data-edge]')?.dataset.edge
    const linking=e.target.closest('.port') || tool==='link'
    const pan=space || tool==='hand' || e.button===1
    touches.set(e.pointerId,start)
    board.setPointerCapture(e.pointerId)
    if (touches.size===2) {
      gesture={pinch:distance(...touches.values()),scale}
      return
    }
    const move=el && !pan && !linking
    gesture={start,x,y,id,el,edge,linking,pan,move,origin:id && points[id]}
  }
  board.onpointermove=e=>{
    if (!gesture || !touches.has(e.pointerId)) return
    const p=screen(e), g=gesture
    touches.set(e.pointerId,p)
    if ('pinch' in g) {
      if (touches.size===2) zoom(g.scale*distance(...touches.values())/Math.max(g.pinch,1))
      return
    }
    if (distance(g.start,p)<4 && !g.drag) return
    g.drag=true
    const dx=p.x-g.start.x,dy=p.y-g.start.y
    if (g.linking && g.id && !g.pan) {
      const a=inside(g.start), b=inside(p)
      renderEdges()
      $('#wires').insertAdjacentHTML('beforeend',`<path d="M${a.x} ${a.y} L${b.x} ${b.y}" stroke="var(--accent)" stroke-width="2" stroke-dasharray="6 4"/>`)
    } else if (g.move) {
      const node=graph.nodes.find(n=>n.id===g.id)
      if (!named(node)) return
      const snap=v=>Math.round(v/5)*5
      const pos=point(snap(g.origin.x+dx/scale),snap(g.origin.y+dy/scale))
      points[g.id]=pos
      g.el.style.left=pos.x+'px';g.el.style.top=pos.y+'px'
      renderEdges()
    } else {
      x=g.x+dx;y=g.y+dy
      transform()
    }
  }
  board.onpointercancel=()=>{
    touches.clear()
    if (gesture?.move) actions.refresh()
    gesture=null
  }
  board.onpointerup=e=>{
    touches.delete(e.pointerId)
    const g=gesture
    gesture=null
    if (!g || 'pinch' in g || g.pan) return
    if (g.linking && g.id) {
      renderEdges()
      const target=atId(document.elementFromPoint(e.clientX,e.clientY))
      const a=first || g.id
      if (target && target!==a) {
        setTool('select')
        actions.connect(a,target)
      } else setTool('link',g.id)
    } else if (g.drag && g.move) {
      if (points[g.id]===g.origin) return toast('Give this block a name in Code to position it.')
      actions.position(points)
    } else if (!g.drag) {
      if (g.id) actions.select(g.id)
      else if (g.edge!==undefined) actions.edge(+g.edge)
      else if (['note','text'].includes(tool)) {
        actions.add(tool,inside(screen(e)))
        setTool('select')
      } else {
        setTool('select')
        actions.deselect()
      }
    }
  }
  // Captured mouse events target the board. Resolve double clicks by location.
  board.ondblclick=e=>{
    const target=document.elementFromPoint(e.clientX,e.clientY)
    const id=atId(target)
    if (id) actions.open(id)
    else if (target===board) actions.browse(inside(screen(e)))
  }
  board.addEventListener('click',e=>{
    const id=atId(e.target)
    if (e.detail===0 && id) {
      if (e.target.closest('.port')) setTool('link',id)
      else if (first) {actions.connect(first,id);setTool('select')}
      else actions.select(id)
    }
  })
  board.ondragover=e=>e.preventDefault()
  board.ondrop=e=>{
    e.preventDefault()
    const kind=e.dataTransfer.getData('application/braki')
    if (kind) actions.add(kind,inside(screen(e)))
  }
  window.addEventListener('keydown',e=>{
    if (e.code==='Space' && e.target.matches('body,#board')) {e.preventDefault();space=true}
  })
  window.addEventListener('keyup',e=>{if(e.code==='Space') space=false})
  const map=$('#map')
  map.onclick=e=>{
    const r=map.getBoundingClientRect(), b=bounds(points), k=Math.min(118/b.w,73/b.h)
    focus(point(b.x+b.w/2+(e.clientX-r.left-74)/k,b.y+b.h/2+(e.clientY-r.top-49)/k))
  }
  map.onkeydown=e=>{if(e.key==='Enter') fit()}
  new ResizeObserver(fit).observe(board)
  return {
    draw,fit,setTool,zoom:factor=>zoom(factor?scale*factor:1),
    image:()=>artworkFile(graph,points,direction,getComputedStyle(board)),
    get graph(){return graph},get points(){return points},
    reveal(id) {
      const p=points[id]
      if (!p) return
      if (p.x*scale+x<0 || (p.x+W)*scale+x>board.clientWidth || p.y*scale+y<0 || (p.y+H)*scale+y>board.clientHeight-62)
        focus(point(p.x+W/2,p.y+H/2))
    }
  }
}
