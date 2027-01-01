// 网页里有没有没写完的内容：'safe' 没有；'busy:…' 有；'unsure:…' 看不清。冒号后面是那个输入框的名称，不含内容。
// 只认你动过的输入框，网页自己藏着的或预先填好的不算。
// 参数 quitting：准备退出时为 true；准备休眠时为 false，这时只要写信窗口还开着就留着，免得回来时不见了。
(quitting) => {
  const WORDS = /search|ask gmail|搜索|搜尋|检索|查找/i
  const searchRole = (e) => e.getAttribute('role') === 'searchbox' || Boolean(e.closest('[role=search]'))
  const search = (e) => e.type === 'search' || e.name === 'q' || searchRole(e)
    || WORDS.test([e.name, e.id, e.placeholder, e.getAttribute('aria-label')].join(' '))
  const text = (e) => (e.value ?? e.innerText ?? '').trim()
  const label = (e) => [e.getAttribute('aria-label'), e.placeholder, e.title, e.name, e.id, e.tagName.toLowerCase()].find((n) => typeof n === 'string' && n.trim()).trim().slice(0, 40)
  const shown = (e, w, h) => {
    const r = e.getBoundingClientRect()
    return r.width >= w && r.height >= h && (e.checkVisibility?.({ visibilityProperty: true }) ?? true)
  }
  const look = (d) => {
    const all = (selector) => [...d.querySelectorAll(selector)]
    const known = d.defaultView?.__maildownTouched
    // 没能记录的页面，只好都当作动过。
    const touched = (e) => !known || known.has(e)
    const usable = (e) => !e.readOnly && !e.disabled && !search(e)
    const editors = [...all('[contenteditable]:not([contenteditable="false" i])'), ...all('textarea')].filter(usable)
    if (d.designMode === 'on' && d.body) editors.push(d.body)
    const inputs = all('input:not([type]),input[type=text],input[type=email],input[type=tel],input[type=url]').filter(usable)
    const written = [...editors, ...inputs].find((e) => touched(e) && text(e))
    if (written) return `busy:${label(written)}`
    // 写信窗口开着，但还没有字：可能只加了附件。
    const open = editors.find((e) => shown(e, 160, 60))
    if (open && (!quitting || [...editors, ...inputs].some(touched))) return `busy:${label(open)}`
    const file = all('input[type=file]').find((e) => e.files?.length)
    if (file) return `busy:${label(file)}`
    let answer = 'safe'
    for (const frame of all('iframe')) {
      let inner = null
      try { inner = frame.contentDocument } catch {}
      if (inner) {
        const found = look(inner)
        if (found.startsWith('busy')) return found
        if (found !== 'safe') answer = found
      } else if ((touched(frame) || d.activeElement === frame) && shown(frame, 60, 20)) answer = `unsure:${label(frame)}`
    }
    return answer
  }
  return look(document)
}
