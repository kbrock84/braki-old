import { samples } from './model.js'

export const draft = (name,source,version=null,disk=false) =>
  ({name, source, disk, version, saved:source, undo:[], redo:[], error:'', changes:0, savedChanges:0})

export const fileName = text => (text.toLowerCase().replace(/\.braki$/,'').replace(/[^a-z0-9_-]+/g,'-')
  .replace(/^-+|-+$/g,'').slice(0,100) || 'diagram') + '.braki'
export function unique(name, files) {
  let result = name
  for (let i=2; files.some(f=>f.name.toLowerCase()===result.toLowerCase()); i++) result=name.replace(/\.braki$/, `-${i}.braki`)
  return result
}

export async function openDrafts() {
  return new Promise((resolve,reject)=>{
    const request = indexedDB.open('braki',1)
    request.onupgradeneeded = () => {
      const store = request.result.createObjectStore('diagrams',{keyPath:'name'})
      for (const [name,source] of Object.entries(samples)) store.add({name,source,version:1})
    }
    request.onerror = () => reject(request.error)
    request.onsuccess = () => {
      const db = request.result
      const list = db.transaction('diagrams').objectStore('diagrams').getAll()
      list.onerror = () => reject(list.error)
      list.onsuccess = () => resolve({
        files:list.result.map(f=>draft(f.name,f.source,f.version)),
        write(name,source,version) {
          return new Promise((done,fail)=>{
            const tx = db.transaction('diagrams','readwrite')
            const store = tx.objectStore('diagrams')
            const read = store.get(name)
            const next = (version||0)+1
            read.onsuccess = () => {
              if ((read.result?.version ?? null)!==version) return tx.abort()
              if (source===null) store.delete(name)
              else store.put({name,source,version:next})
            }
            tx.oncomplete = () => done(next)
            tx.onabort = () => fail(new Error(tx.error?.message || 'Changed in another tab. Save a copy to keep both versions.'))
          })
        }
      })
    }
  })
}

export function bridge(link) {
  const match = /^(?:https?:\/\/[^#]+#connect=)?(\d{1,5})\.([a-f0-9]{64})$/.exec(link.trim())
  if (!match || Number(match[1])>65535) throw Error('Paste the complete link printed by braki edit.')
  async function post(path,body) {
    let result
    try {
      result=await fetch(`http://127.0.0.1:${match[1]}/${path}`, {
        method:'POST', redirect:'error', credentials:'omit', signal:AbortSignal.timeout(8000),
        headers:{'X-Braki-Key':match[2],'Content-Type':'application/json'}, body:JSON.stringify(body)
      })
    } catch {
      throw Error('CLI unreachable. Check the terminal and local network permission.')
    }
    if (result.status===403) throw Error('Link expired. Connect with the latest link.')
    const data=await result.json()
    if (!result.ok) throw Error(data.error||'Check that the file is smaller than 512 KiB.')
    return data
  }
  return {
    list: files => post('files',{known:Object.fromEntries(files.map(f=>[f.name,f.version]))}),
    write: async (name,source,version) => (await post('save',{name,source,version})).version,
    run: (name,version) => post('run',{name,version})
  }
}

// Keep writes in order even when switching diagrams mid-save.
export function save(file, store, status) {
  if (file.writing) return file.writing
  file.writing = (async()=>{
    while (file.savedChanges!==file.changes && !file.error) {
      const {changes,name,source,version}=file
      try {
        file.version=await store.write(name,source,version)
        file.saved=source
        file.savedChanges=changes
      } catch (error) {
        file.error=error.message
      }
    }
  })().finally(()=>{file.writing=null; status()})
  return file.writing
}
