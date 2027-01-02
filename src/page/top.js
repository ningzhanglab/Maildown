// 网页最上面一行是什么颜色，写成 "红,绿,蓝"。看不准时（图片、渐变、别的网站的框架）返回空。
(() => {
  const at = (x) => {
    for (let e = document.elementFromPoint(x, 2); e; e = e.parentElement || e.getRootNode().host) {
      const style = getComputedStyle(e)
      if (e.tagName === 'IFRAME' || style.backgroundImage !== 'none') return ''
      const [r, g, b, a = 1] = (style.backgroundColor.match(/^rgba?\((.+)\)$/)?.[1] ?? '').split(/[ ,/]+/).map(Number)
      if (Number.isNaN(b ?? NaN)) return ''
      if (a > .98) return [r, g, b].map(Math.round).join()
    }
    // 什么底色都没写，就是浏览器的白底，系统是深色时也一样。网页说自己支持深色时，底色说不准。
    const scheme = getComputedStyle(document.documentElement).colorScheme + (document.querySelector('meta[name=color-scheme]')?.content ?? '')
    return scheme.includes('dark') ? '' : '255,255,255'
  }
  const [left, middle, right] = [.25, .5, .75].map((part) => at(innerWidth * part))
  return left === right ? left : middle
})()
