import { $, esc, modal } from './ui.js'

export const shortcuts = [
  ['V','Select and move'],['B','Browse every block'],['C','Connect two blocks'],['H / Space','Pan the canvas'],
  ['T / N','Place text or a note'],['F','Fit the whole diagram'],['+ / −','Zoom in or out'],
  ['/','Search blocks'],['Enter','Open the selected sub-diagram'],['Delete','Remove selection'],
  ['Ctrl Z','Undo'],['Ctrl Shift Z','Redo'],['Ctrl S','Save now'],['Esc','Cancel or go up a level'],['?','Keyboard shortcuts']
]
export const keys = () => shortcuts.map(([key,name])=>`<div class="key"><span>${name}</span><kbd>${key}</kbd></div>`).join('')
const articles = {
  'First diagram': `Start with **+** beside Diagrams. Name the drawing and choose a blank canvas or an editable example. The name in the header opens the diagram menu.

## Connect a few blocks
1. Add an Input. Select its card, change Label to “Subject” and apply. The small name in braces is the permanent reference.
2. Pick AI agent. In Instructions, write ¦Summarize \${input} in one sentence.¦ Use a result chip to insert the exact reference.
3. Press ¦C¦, then choose the input and the agent in order. You can also drag the little + on a card onto another card.
4. Add a Decision and connect the agent to it. Add two End blocks. Select each outgoing wire from the decision and set its outcome to ¦yes¦ or ¦no¦.
5. Open Code to see the program. Choose Run to check it before giving the CLI any work.

## Sketch first
Use Step, Text and Note to think out loud. A Step is just a waypoint. Agents, scripts and questions do work. Drag a block from the library to put it exactly where you want. Double-click empty space for the library at that point. Drag the background to pan, scroll to zoom and press F to fit.

Auto layout clears manual positions at the current level. The editor keeps positions as ¦// @position¦ comments. Braki's own SVG renderer lays out from the language, including rows, columns and grids. Use Export → Canvas SVG for the illustrated view, or Braki SVG for that renderer's precise placement, sequence diagrams and shapes.`,
  'Sub-diagrams': `A sub-diagram can keep ten related steps under one card. Double-click the card, use the sidebar tree, or choose Open in its inspector. Use the breadcrumb to come back.

## Steps in one workflow
A Sub-diagram block creates a named ¦group¦ with Start and End inside it. Join your new steps between those two blocks and remove the direct Start → End wire. Outside the group, a new connection goes to the first or from the last block. Code can target any named step inside.

~~~braki
prepare = group[Prepare] {
  read = input("Topic")
  plan = prompt("Outline", "Plan a talk on \${read}")
  {read} > {plan}
}
review = ask("Approve?", "\${plan}")
{plan} > {review}
~~~

Run always uses the entire active file, including steps in groups. Names are unique across that file. Wires across a boundary are shown in the parent view. A wire pointing at a group itself cannot be executed.

## Reuse a drawing
Use the title menu to embed a second drawing in the same workspace. That writes ¦part = open("./part.braki")¦ and a node of that type. Open its card to edit the original, then return from the sidebar. Save or import both files together. An embedded file supplies an illustration. Its steps never execute from the parent. Use a group for that. Recursive embeds are rejected.`,
  'Storage and agents': `## Browser drafts
Braki saves edits to IndexedDB in this browser profile. No sign-in or cloud upload is involved. Private windows and clearing site data can erase drafts. Export a .braki file to keep a portable copy. Import opens an independent draft. Files with the same name get a numbered copy.

## Work on disk
Build the CLI with Rust 1.88 or later in the Braki repository using ¦cargo install --path .¦. Change to your project folder and run:

~~~sh
braki edit --no-open
~~~

Choose Connect CLI and paste the private link. With --no-open the terminal prints a separate link for each live run. Allow local network access if the browser asks. Use ¦braki edit¦ to open the editor and live runs automatically. A connected tab can read and save regular .braki files in that directory and request runs. Use a dedicated directory. Keep the link secret. Ctrl+C in the terminal revokes access.

Browser drafts and the connected folder appear separately. To move a draft, select it, click the title and choose Save copy to CLI. The original stays in this browser. Open a file in the CLI folder to save edits directly there. Names use letters, numbers, spaces, hyphens, underscores and dots. Files are limited to 512 KiB. Use the CLI directly for custom HTML, images and code templates.

## Hand off to an agent
Give an agent access to the same folder and a small request such as this one.

~~~text
Read braki guide. Edit release-pipeline.braki to add a manual
approval before the build. Keep existing step names. Run
braki check release-pipeline.braki and fix any errors.
~~~

External edits appear automatically. If both sides edit at once, saving pauses. Save your version as a new browser draft before reloading the disk file. The session link stays in this tab's session storage until you disconnect or close the tab.`,
  'Running workflows': `## Try a run without an agent
Open Issue triage, connect the CLI and save a copy to its folder. Click Run, review the steps, then open the local run. Approve the plan in the separate live page and answer the questions there. That page can stop the workflow and display results. Check the terminal for the private live link or missing programs.

## Branches and results
Multiple plain outgoing arrows run in parallel. When paths meet, Braki waits for the incoming work. Outcomes such as ¦ok¦ or ¦failed¦ choose branches. A label describes a wire without changing execution. A plain arrow beside outcomes is the fallback.

Use ¦\${name}¦ to insert a result into another step. For scripts, ¦\${check.err}¦, ¦\${check.code}¦ and JSON fields such as ¦\${check.owner}¦ are available. Wire results upstream of their consumers. An input can also supply a value without an arrow.

## Before approving
Prompts go to an installed, signed-in agent. Agents can read beyond the workspace and may send what they read to their provider. Allow editing only when necessary. Editable agents normally work on a separate Git copy made from the last commit.

Scripts run with your permissions. Read each command before accepting. The release example uses npm scripts and a publish dry run, which can still run package hooks. Use a trusted project. Never put secrets in a diagram. Run logs live in ¦~/.braki/runs¦. An “always” approval is stored in ¦~/.braki/approved¦.`,
  'Keyboard shortcuts': '',
}

function inline(s) {
  return esc(s).replace(/\x60([^\x60]+)\x60/g,'<code>$1</code>').replace(/\*\*(.+?)\*\*/g,'<strong>$1</strong>')
}
function markdown(source) {
  return source.replaceAll('¦','`').replaceAll('~~~','```').split('```').map((part,i)=>{
    if (i%2) return `<pre>${esc(part.split('\n').slice(1).join('\n').trim())}</pre>`
    return part.trim().split(/\r?\n\s*\r?\n/).map(chunk=>{
      const lines=chunk.split(/\r?\n/)
      if (chunk.startsWith('|')) return '<div class="table"><table>'+lines.filter((_,i)=>i!==1).map(row=>
        '<tr>'+row.split('|').slice(1,-1).map(c=>'<td>'+inline(c)+'</td>').join('')+'</tr>').join('')+'</table></div>'
      return lines.map(line=>{
        if (line.startsWith('#')) return '<h2>'+inline(line.replace(/^#+ /,''))+'</h2>'
        return '<p>'+inline(line.replace(/^- /,'• '))+'</p>'
      }).join('')
    }).join('')
  }).join('')
}
let chapters
export async function docs(initial='First diagram') {
  if (!chapters) {
    const source=await fetch('guide.md').then(r=>r.text())
    chapters={...articles, 'Language reference':source.split('\n## ')[0]}
    for (const chapter of source.split('\n## ').slice(1)) {
      const title=chapter.split('\n')[0].trim()
      chapters[title]=chapter.slice(title.length)
    }
  }
  const dialog=modal('Braki docs',`<div class="reader"><nav>${Object.keys(chapters).map(key=>
    `<button data-page="${esc(key)}">${esc(key)}</button>`).join('')}</nav><article></article></div>`,'docs')
  function page(key) {
    for (const el of dialog.querySelectorAll('[data-page]')) el.classList.toggle('chosen',el.dataset.page===key)
    const article=dialog.querySelector('article')
    article.innerHTML=`<h1>${esc(key)}</h1>`+(key==='Keyboard shortcuts'?keys():markdown(chapters[key]))
    article.scrollTop=0
  }
  $('.reader nav').onclick=e=>{if(e.target.dataset.page) page(e.target.dataset.page)}
  page(initial)
}
