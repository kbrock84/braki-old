const icons = {
  sidebar:'M3 4h18v16H3zM9 4v16', plus:'M5 12h14M12 5v14', minus:'M5 12h14',
  chevron:'m6 9 6 6 6-6', right:'m9 6 6 6-6 6', close:'M6 6l12 12M6 18 18 6',
  more:'M5 12h.1m7 0h.1m7 0h.1', folder:'M3 17V5h7l2 3h9v3M3 19l2-8h17l-2 8z',
  flow:'M9 3h6v5H9zM3 16h6v5H3zM15 16h6v5h-6zM12 8v4M6 16v-4h12v4',
  layers:'m2 8 10-5 10 5-10 5zM2 12l10 5 10-5M2 16l10 5 10-5',
  canvas:'M4 4h6v6H4zM14 14h6v6h-6zM10 7h7v7M7 14v3h3',
  code:'m7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16', moon:'M20.7 14.2A9 9 0 0 1 9.8 3.3a9 9 0 1 0 10.9 10.9z',
  sun:'M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1',
  book:'M12 6Q8 3 2 5v14q6-2 10 1 4-3 10-1V5q-6-2-10 1v14',
  export:'M4 15v5h16v-5M12 15V3M7 8l5-5 5 5', download:'M4 15v5h16v-5M12 15V3M7 10l5 5 5-5',
  play:'M6 4v16l14-8z', check:'M4 12l5 5 11-11', grid:'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  saved:'M7 18H6A4 4 0 0 1 5 10a7 7 0 0 1 13-1 4.5 4.5 0 0 1 1 9h-2M9 15l2 2 4-5',
  search:'M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0M15 15l6 6',
  terminal:'M3 4h18v16H3zM7 9l3 3-3 3m6 0h4', undo:'M4 10h10a6 6 0 0 1 6 6v2M9 5l-5 5 5 5',
  redo:'M20 10H10a6 6 0 0 0-6 6v2M15 5l5 5-5 5', arrange:'M4 3v18M9 5h11v5H9zM9 14h7v5H9z',
  fit:'M4 9V4h5M15 4h5v5m0 6v5h-5M9 20H4v-5', pointer:'m4 3 16 9-7 1-3 7z',
  hand:'M6 12V6a1.7 1.7 0 0 1 3.4 0v5-7a1.7 1.7 0 0 1 3.4 0v7-6a1.7 1.7 0 0 1 3.4 0v6-3a1.7 1.7 0 0 1 3.4 0v6q0 7-7 7-4 0-6-3l-4-6q-1-3 2-2l1.4 2z',
  box:'M14 4H4v16h16V10m-4-5h6m-3-3v6', connect:'M7 17a2 2 0 1 1-4 0 2 2 0 0 1 4 0M7 17h3q2 0 2-2V9q0-2 2-2h7m-4-4 4 4-4 4',
  note:'M4 4h16v10l-6 6H4zM14 20v-6h6', type:'M4 8V5h16v3M12 5v15M8 20h8',
  keyboard:'M2 5h20v14H2zM6 9h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M6 12h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M8 15h8',
  copy:'M8 8h12v13H8zM4 16V3h12', trash:'M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7',
  warn:'M12 3 2 20h20zM12 10v4m0 3v.1', edit:'M4 16 16 4l4 4L8 20H4zM13 7l4 4',
  arrow:'M3 12h18m-6-6 6 6-6 6', open:'M13 4h7v7M20 4 9 15M9 5H4v15h15v-5',
  plug:'m8 3 3 3m2-5 3 3m-2 2 5 5-5 5a5 5 0 0 1-7-7l5-5M7 16l-5 5',
}
export const icon = (key, size=18) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" aria-hidden="true" fill="${['pointer','play'].includes(key)?'currentColor':'none'}" stroke="currentColor" stroke-width="${key==='more'?3:1.75}" stroke-linecap="round" stroke-linejoin="round"><path d="${icons[key]}"/></svg>`
export const $ = s => document.querySelector(s)
export const $$ = s => [...document.querySelectorAll(s)]
export const esc = text => String(text ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&#39;'}[c]))
export function decorate() {
  for (const el of $$('[data-icon]')) {
    el.innerHTML = icon(el.dataset.icon) + (el.textContent ? `<span>${el.textContent}</span>` : '')
    if (el.title) el.setAttribute('aria-label', el.title)
  }
}
export const button = (action, key, label, css='') => `<button type="button" class="${css}" data-action="${action}">${key ? icon(key) : ''}${esc(label)}</button>`
export const close = `<button data-action="close" class="icon" title="Close" aria-label="Close">${icon('close')}</button>`
let timeout
export function toast(message, time=3600) {
  const el = $('#toast')
  el.textContent = message
  el.hidden = false
  clearTimeout(timeout)
  timeout = setTimeout(() => el.hidden = true, time)
}

export function modal(title, content, css='') {
  const dialog = $('#modal')
  dialog.className = css
  dialog.innerHTML = `<div class="heading"><h1>${esc(title)}</h1>${close}</div>${content}`
  if (!dialog.open) dialog.showModal()
  dialog.scrollTop = 0
  return dialog
}
export function menu(anchor, html) {
  const el = $('#menu')
  el.innerHTML = html
  el.hidden = false
  const r = anchor.getBoundingClientRect()
  el.style.left = Math.max(6, Math.min(r.left, innerWidth-el.offsetWidth-10))+'px'
  el.style.top = (r.bottom+el.offsetHeight+8 > innerHeight ? r.top-el.offsetHeight-5 : r.bottom+6)+'px'
}
export function download(name, content, type) {
  const a = document.createElement('a')
  a.href = URL.createObjectURL(new Blob([content], {type}))
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 30000)
}
