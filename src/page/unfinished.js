// 网页里有没有没写完的内容：'busy' 有，'unsure' 看不清，'safe' 没有。只有 'safe' 才能关掉网页。
(() => {
  const WORDS = /search|搜索|搜尋|检索|查找/i
  const searchRole = (e) => e.getAttribute('role') === 'searchbox' || Boolean(e.closest('[role=search]'))
  const search = (e) => e.type === 'search' || e.name === 'q' || searchRole(e)
    || WORDS.test([e.name, e.id, e.placeholder, e.getAttribute('aria-label')].join(' '))
  const text = (e) => (e.value ?? e.innerText ?? '').trim()
  const shown = (e, w, h) => {
    const r = e.getBoundingClientRect()
    return r.width >= w && r.height >= h && (e.checkVisibility?.({ visibilityProperty: true }) ?? true)
  }
  // 写信框开着就算没写完，哪怕还没有字：可能只加了附件。收起来的写信框，有字才算。
  const writing = (e) => text(e) || shown(e, 160, 60)
  const look = (d) => {
    const all = (selector) => [...d.querySelectorAll(selector)]
    const editors = all('[contenteditable]:not([contenteditable="false" i])')
    if (d.designMode === 'on' && d.body) editors.push(d.body)
    if (editors.some((e) => !searchRole(e) && writing(e))) return 'busy'
    const open = (e) => !e.readOnly && !e.disabled && !search(e)
    if (all('textarea').some((e) => open(e) && writing(e))) return 'busy'
    if (all('input:not([type]),input[type=text],input[type=email],input[type=tel],input[type=url]').some((e) => open(e) && text(e))) return 'busy'
    // Gmail 的写信窗口收起来时，主题框仍在。
    if (d.querySelector('input[name=subjectbox]') || all('input[type=file]').some((e) => e.files?.length)) return 'busy'
    let answer = 'safe'
    for (const frame of all('iframe')) {
      let inner = null
      try { inner = frame.contentDocument } catch {}
      if (inner) {
        const found = look(inner)
        if (found === 'busy') return found
        if (found === 'unsure') answer = found
        continue
      }
      // 没点进去过的，例如广告，不会有你写的内容。
      const touched = d.defaultView?.__maildownTouched
      const used = touched ? touched.has(frame) || d.activeElement === frame : true
      if (used && shown(frame, 60, 20)) answer = 'unsure'
    }
    return answer
  }
  return look(document)
})()
