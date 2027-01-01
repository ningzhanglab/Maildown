// 网页里有没有没写完的内容：'busy' 有，'unsure' 看不清，'safe' 没有。只有 'safe' 才能休眠。
// 只认你动过的输入框和开着的写信窗口，网页自己藏着的不算。
(() => {
  const WORDS = /search|ask gmail|搜索|搜尋|检索|查找/i
  const searchRole = (e) => e.getAttribute('role') === 'searchbox' || Boolean(e.closest('[role=search]'))
  const search = (e) => e.type === 'search' || e.name === 'q' || searchRole(e)
    || WORDS.test([e.name, e.id, e.placeholder, e.getAttribute('aria-label')].join(' '))
  const text = (e) => (e.value ?? e.innerText ?? '').trim()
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
    if ([...editors, ...inputs].some((e) => touched(e) && text(e))) return 'busy'
    // 写信窗口开着，但还没有字：可能只加了附件。
    if (editors.some((e) => shown(e, 160, 60)) || all('input[type=file]').some((e) => e.files?.length)) return 'busy'
    let answer = 'safe'
    for (const frame of all('iframe')) {
      let inner = null
      try { inner = frame.contentDocument } catch {}
      if (inner) {
        const found = look(inner)
        if (found === 'busy') return found
        if (found === 'unsure') answer = found
      } else if ((touched(frame) || d.activeElement === frame) && shown(frame, 60, 20)) answer = 'unsure'
    }
    return answer
  }
  return look(document)
})()
