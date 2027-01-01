// 记下你动过的地方：点进去或写过字的输入框，以及点进去过的内嵌页面。只记是哪个，不记内容。
(() => {
  if (window.__maildownTouched) return
  const touched = new WeakSet()
  Object.defineProperty(window, '__maildownTouched', { value: touched })
  const note = (e) => {
    if (document.designMode === 'on' && document.body) touched.add(document.body)
    const box = e.target?.closest?.('[contenteditable]:not([contenteditable="false" i]),textarea,input')
    if (box) touched.add(box)
  }
  for (const name of ['focusin', 'input', 'change', 'drop']) window.addEventListener(name, note, true)
  // 多久没碰过这个网页了（毫秒）。不点窗口也能滚动，所以不能只看焦点。
  let last = Date.now()
  Object.defineProperty(window, '__maildownIdle', { value: () => Date.now() - last })
  for (const name of ['wheel', 'scroll', 'pointermove', 'pointerdown', 'keydown']) window.addEventListener(name, () => { last = Date.now() }, { capture: true, passive: true })
  // 别的网站的内嵌页面读不到内容，但要在里面写字，必须先点进去。
  window.addEventListener('blur', () => setTimeout(() => {
    const frame = document.activeElement
    if (frame?.tagName === 'IFRAME') touched.add(frame)
  }))
})()
