// Small dimensional illustrations, shaded with local vector gradients so SVGs
// stay self-contained and sharp at any zoom level.
const palette = {
  purple:['#c4afff','#8c65fc','#5635cd'],
  gold:['#ffe486','#ffb331','#e47c09'],
  blue:['#91caff','#438dfa','#1752d1'],
  green:['#90f4ce','#2fcba6','#068d85'],
  coral:['#ffb7b2','#ff737d','#d83362'],
  slate:['#e7ecf6','#9ba9c1','#647697'],
  orange:['#ffca83','#ff9050','#eb5b30'],
}
let counter=0
const strokes=new Map()
export function registerVectors(paths) {
  for(const [type,path] of paths) strokes.set(type,path)
}
const pictograms={
  api:'m12 2 9 5v10l-9 5-9-5V7zm0 0v10m0 0 9 5m-9-5-9 5',
  queue:'M4 6v12M9 4v16m6-16v16m5-14v12', user:'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21a8 7 0 0 1 16 0',
  cloud:'M6 18a4 4 0 0 1-1-8 7 7 0 0 1 13 0 4 4 0 0 1 0 8z',
  start:'M7 5v14l12-7z', type:'M4 5h16M12 5v14M9 19h6',
}
export function illustration(type, size) {
  const id='art'+counter++
  let defs=''
  const gradient=(name,...colors)=>{
    defs+=`<linearGradient id="${id+name}" x1=".2" x2=".8" y2="1">${colors.map((color,i)=>`<stop offset="${i/(colors.length-1)}" stop-color="${color}"/>`).join('')}</linearGradient>`
    return `url(#${id+name})`
  }
  const path=(d,fill)=>`<path d="${d}" fill="${fill}"/>`
  const stroke=(d,color,width=2.5)=>`<path d="${d}" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"/>`
  const rect=(x,y,w,h,r,c)=>`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${c}"/>`
  const circle=(x,y,r,c)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="${c}"/>`
  const color={
    input:'orange',run:'blue',group:'green',ask:'gold',if:'gold',node:'slate',
    end:'green',ok:'green',deploy:'blue',chat:'coral',email:'coral',note:'gold',
    db:'blue',start:'green',api:'green',queue:'orange',alert:'coral',err:'coral',
    terminal:'blue',file:'blue',doc:'orange',text:'slate'
  }[type]||'purple'
  const [light,mid,deep]=palette[color]
  const fill=gradient('top',light,mid,deep),side=gradient('side',mid,deep),shine=gradient('shine','#ffffff',light)
  const white='#ffffff'
  let body=''
  switch (type) {
    case 'input': case 'file': case 'doc':
      body=`<g transform="rotate(-8 22 23)">${rect(7,6,30,37,5,side)}${rect(7,4,30,37,5,fill)}
        ${rect(10,7,24,30,3,shine)}${stroke('M15 15h14M15 21h10M15 27h7',deep,2.2)}</g>`+
        path('M25 31 38 16q2-2 4 0l2 2q1 1 0 3L31 36l-8 3z','#414263')+
        path('m25 31 11-13 6 5-11 13-8 3z',gradient('pencil','#ffe892','#ffb327'))+
        path('m25 31 6 5-8 3z','#fee3cf')+path('m24 35 3 3-4 1z','#414263')+stroke('M29 31 38 21','#fff6bb',1.4)
      break
    case 'gpt':case 'claude':case 'grok':case 'ai':case 'prompt':case 'bot':
      body=rect(2,21,44,14,6,side)+stroke('M24 8v8',deep,3)+circle(24,7,4,fill)+
        rect(6,14,36,28,10,side)+rect(6,12,36,28,10,fill)+
        rect(10,17,28,18,7,shine)+rect(11,18,26,15,6,gradient('face','#4b3e8a','#221c4a'))+
        rect(17,22,3.6,7,1.8,white)+rect(27.4,22,3.6,7,1.8,white)+
        stroke('M16 14h10','#d8c4ff',1.4)
      break
    case 'run':case 'terminal':
      body=rect(3,9,42,33,7,side)+rect(3,6,42,34,7,fill)+
        rect(6,15,36,22,4,gradient('screen','#3158ad','#112668'))+
        circle(10,10.6,1.5,white)+circle(15,10.6,1.5,'#daf1ff')+circle(20,10.6,1.5,'#bcdeff')+
        stroke('m14 21 6 5-6 5m10 0h9',white,2.8)
      break
    case 'group':
      for (let i=2;i>=0;i--) {
        const surface=gradient('layer'+i,...[['#a3f5db','#32caaa'],['#5ae7ce','#16b098'],['#48ccb9','#078489']][i])
        body+=`<g transform="translate(0 ${i*9})">`+
          path('M3 14v3q0 2 3 3l15 7q3 1.4 6 0l15-7q3-1 3-3v-3L24 5Z',i===0?'#0ba18e':'#047779')+
          path('M5 11.5 21 4q3-1.5 6 0l16 7.5q4 2 0 4L27 23q-3 1.5-6 0L5 15.5q-4-2 0-4Z',surface)+'</g>'
      }
      body+=stroke('m9 14 13 6q2 1 4 0l6-2.8','#aff7df',1.4)
      break
    case 'ask':case 'if':
      body=`<g transform="rotate(45 24 24)">${rect(10,10,32,32,7,side)}${rect(8,8,32,32,7,fill)}</g>`+
        stroke('M18.6 19.3c.4-6.5 11.3-6.9 11.3-.2 0 4.4-6 4-6 8',white,3.5)+circle(23.9,33,2,white)
      break
    case 'chat':
      body=path('M4 25c0-10 8-17 20-17s20 7 20 17-9 16-20 16l-6-.5-9 4 1-8z',side)+
        path('M4 22C4 12 12 5 24 5s20 7 20 17-9 16-20 16l-6-.5-9 4 1-8Q4 29 4 22Z',fill)+
        [15,24,33].map(x=>circle(x,22,2.6,white)).join('')
      break
    case 'deploy':
      body=path('M14 29C4 29 5 36 3 44c8-2 15-1 16-11z',gradient('fire','#ff6d35','#ffda5e'))+
        path('M19 13Q8 13 4 25l14-1ZM34 27q0 12-12 17l1-15Z',side)+
        path('M11 26C19 11 29 4 44 4c0 15-7 25-22 33Z',gradient('ship','#f6fbff','#9cc9ff','#487fe6'))+
        path('M30 6q7-3 14-2 0 8-2 14Q34 14 30 6',fill)+circle(29,19,6,white)+circle(29,19,4.5,side)+
        stroke('m12 29 7 7',deep,3)
      break
    case 'db':
      for(const y of [29,18,7]) body+=`<g transform="translate(0 ${y})">`+path('M7 3v9c0 8 34 8 34 0V3Z',side)+
        `<ellipse cx="24" cy="4" rx="17" ry="6" fill="${fill}"/>`+circle(13,11,1.4,white)+'</g>'
      break
    case 'end': case 'ok':
      body=circle(24,25,19,side)+circle(24,23,19,fill)+stroke('m15 23 6.5 6L33 17',white,4)
      break
    case 'note':
      body=path('M6 10q0-5 5-5h26q5 0 5 5v19L29 43H11q-5 0-5-5Z',fill)+
        path('M29 43V33q0-4 4-4h9Z',shine)+stroke('M14 15h20M14 22h14',white)
      break
    default: {
      const d=strokes.get(type)||pictograms[type]||'M5 7h14v10H5zM9 12h6'
      body=rect(5,6,38,38,10,side)+rect(5,4,38,38,10,fill)+
        `<g transform="translate(10 9) scale(1.17)">${stroke(d,white,1.9)}</g>`
    }
  }
  return `<svg class="illustration" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 48 48"><defs>${defs}</defs>${body}</svg>`
}
