// 记下点进去过的内嵌页面。别的网站的内嵌页面读不到内容，但要在里面写字，必须先点进去。
(() => {
  if (window.__maildownTouched) return
  const touched = new WeakSet()
  Object.defineProperty(window, '__maildownTouched', { value: touched })
  window.addEventListener('blur', () => setTimeout(() => {
    const frame = document.activeElement
    if (frame?.tagName === 'IFRAME') touched.add(frame)
  }))
})()
