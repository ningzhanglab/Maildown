const $ = (id) => document.getElementById(id)
const COLORS = ['#5b7f9c', '#b0665c', '#6b8f71', '#b08d4f', '#85719b', '#7c8288']
const TEXT = {
  zh: {
    add: '添加邮箱', back: '后退', reload: '刷新', settings: '邮箱设置', collapse: '收起侧边栏', expand: '展开侧边栏', mailboxes: '邮箱', resize: '拖动调整宽度，双击恢复默认',
    kind: '类型', work: '工作 Outlook', outlook: '个人 Outlook', custom: '其他', url: '网址', name: '名称', group: '分类', color: '标记色', order: '顺序', badge: '角标', badgeHint: '收起侧边栏时显示在图标右下角，最多两个字。留空时，图标相同的邮箱会自动标记。',
    rare: '不常用', rareHint: '移到侧边栏底部，平时折叠起来。',
    chrome: '改用单独的浏览器窗口', chromeHint: '软件里登录不了时再勾选，用 Chrome、Edge 或 Brave 打开。',
    save: '保存', addShort: '添加', cancel: '取消', up: '上移', down: '下移', remove: '删除', removeSure: '确认删除',
    removeHint: '将移除这个邮箱，随后清除它在本机的登录数据。邮件不受影响。',
    welcome: '添加你的邮箱', welcomeText: '每个邮箱打开的都是官方网页，各自独立登录。Maildown 不读取也不保存密码。',
    chromeText: '这个邮箱在单独的浏览器窗口里打开。窗口已经打开时，按 Command + Tab 切换过去。', openWindow: '打开窗口',
    failed: '页面没有打开', failedText: '请检查网络，然后重新载入。', retry: '重新载入',
    rejected: 'Google 不允许在这里登录。请在邮箱设置里改用单独的浏览器窗口。',
    needName: '请填写名称。', needUrl: '请填写完整网址，以 https:// 开头。', badUrl: '网址要以 https:// 开头，并且不能包含密码。',
    noBrowser: '没有找到 Chrome、Edge 或 Brave，请先安装其中一个。', browserFailed: '浏览器没有启动，请重试。', viewFailed: '页面无法创建，请重新打开软件。',
    downloaded: '已存到“下载”：', downloadFailed: '下载没有完成，请重试：', offline: '没有连上，请检查网络。', slow: '页面载入很慢，可以点刷新重试。',
    settingsLocked: '设置文件读不出来，这次的改动不会保存。原文件没有动，请重新打开软件再试。', settingsRestored: '设置文件坏了或不见了，已恢复上一份备份。', settingsLost: '设置文件坏了，也没有备份。坏文件已另存，需要重新添加邮箱。',
    saveFailed: '没有保存成功，请检查磁盘空间。', cleaning: '正在清除已删除邮箱的登录数据，会自动重试。', cleaningBrowser: '请关掉已删除邮箱的浏览器窗口，之后才能清除登录数据。', cleaned: '登录数据已清除。',
    update: (v) => `新版本 ${v}`, updateTip: '打开下载页面', updateFound: '有新版本，点下面那一行去下载。', upToDate: '已经是最新版本。', updateFailed: '没有查到，请稍后再试。',
    menu: '菜单', minimize: '最小化', maximize: '最大化', restore: '还原', close: '关闭', site: '当前网站', stuck: '登录不了？改用浏览器窗口', renameName: '双击重命名', renameGroup: '重命名分类',
    preset: { work: ['工作 Outlook', '工作'], outlook: ['个人 Outlook', '个人'], gmail: ['个人 Gmail', '个人'], custom: ['', '个人'] }, groups: {},
  },
  en: {
    add: 'Add mailbox', back: 'Back', reload: 'Reload', settings: 'Mailbox settings', collapse: 'Collapse sidebar', expand: 'Expand sidebar', mailboxes: 'Mailboxes', resize: 'Drag to resize, double-click to reset',
    kind: 'Type', work: 'Work Outlook', outlook: 'Personal Outlook', custom: 'Other', url: 'Address', name: 'Name', group: 'Group', color: 'Marker', order: 'Order', badge: 'Badge', badgeHint: 'Shown on the icon when the sidebar is collapsed, up to 2 characters. Leave empty to mark only mailboxes with the same icon.',
    rare: 'Rarely used', rareHint: 'Moves to a folded section at the bottom of the sidebar.',
    chrome: 'Use a separate browser window', chromeHint: 'If you can’t sign in here. Opens Chrome, Edge or Brave.',
    save: 'Save', addShort: 'Add', cancel: 'Cancel', up: 'Move up', down: 'Move down', remove: 'Delete', removeSure: 'Confirm delete',
    removeHint: 'This removes the mailbox, then clears its sign-in data from this Mac. Your mail is not affected.',
    welcome: 'Add your mailboxes', welcomeText: 'Each mailbox opens its official website with its own sign-in. Maildown never reads or stores your password.',
    chromeText: 'This mailbox opens in its own browser window. If it’s already open, press Command + Tab to switch to it.', openWindow: 'Open window',
    failed: 'The page didn’t open', failedText: 'Check your connection, then reload.', retry: 'Reload',
    rejected: 'Google doesn’t allow signing in here. In mailbox settings, choose Use a separate browser window.',
    needName: 'Enter a name.', needUrl: 'Enter a full address starting with https://.', badUrl: 'The address must start with https:// and can’t contain a password.',
    noBrowser: 'Chrome, Edge or Brave wasn’t found. Install one of them first.', browserFailed: 'The browser didn’t start. Try again.', viewFailed: 'The page couldn’t be created. Reopen Maildown.',
    downloaded: 'Saved to Downloads: ', downloadFailed: 'Download didn’t finish. Try again: ', offline: 'Couldn’t connect. Check your network.', slow: 'This page is slow to load. You can try Reload.',
    settingsLocked: 'The settings file can’t be read, so changes won’t be saved. The file was left as is. Reopen Maildown to try again.', settingsRestored: 'The settings file was damaged or missing. The last backup was restored.', settingsLost: 'The settings file is damaged and there is no backup. A copy was kept. Add your mailboxes again.',
    saveFailed: 'Your change wasn’t saved. Check your disk space.', cleaning: 'Clearing sign-in data of the deleted mailbox. This retries by itself.', cleaningBrowser: 'Close the deleted mailbox’s browser window so its sign-in data can be cleared.', cleaned: 'Sign-in data cleared.',
    update: (v) => `Version ${v} is out`, updateTip: 'Open the download page', updateFound: 'A new version is out. Use the button below to download it.', upToDate: 'You have the latest version.', updateFailed: 'Couldn’t check. Try again later.',
    menu: 'Menu', minimize: 'Minimize', maximize: 'Maximize', restore: 'Restore', close: 'Close', site: 'Current site', stuck: 'Can’t sign in? Use a browser window', renameName: 'Double-click to rename', renameGroup: 'Rename group',
    preset: { work: ['Work Outlook', 'Work'], outlook: ['Personal Outlook', 'Personal'], gmail: ['Personal Gmail', 'Personal'], custom: ['', 'Personal'] },
    groups: { 工作: 'Work', 个人: 'Personal', 学校: 'School', 其他: 'Other' },
  },
}
// Windows 上说法不同的几句。
const WINDOWS = {
  zh: { chromeText: '这个邮箱在单独的浏览器窗口里打开。窗口已经打开时，按 Alt + Tab 切换过去。' },
  en: {
    chromeText: 'This mailbox opens in its own browser window. If it’s already open, press Alt + Tab to switch to it.',
    removeHint: 'This removes the mailbox, then clears its sign-in data from this PC. Your mail is not affected.',
  },
}
const windows = document.body.classList.contains('windows')
let lang = ''
const t = (key) => (windows && WINDOWS[lang || 'zh'][key]) || (TEXT[lang || 'zh'][key] ?? key)
const groupName = (g) => t('groups')[g] ?? g
function translate() {
  document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en'
  document.querySelectorAll('[data-t]').forEach((n) => { n.textContent = t(n.dataset.t) })
  document.querySelectorAll('[data-tip]').forEach((n) => tip(n, n.dataset.tip))
  formText()
}
function tip(node, key) { node.ariaLabel = t(key); if (node.tagName === 'BUTTON') node.title = t(key) }
const form = $('form')
let state = { items: [], selected: null }
let editing = null // 正在编辑的邮箱 id
let touched = false
let resizing = false // 正在拖动侧边栏边缘
let moved = 0 // 设置里上移、下移了几步，保存时才生效
let noteTimer
let enterTimer
let noteText = ''
let noticeShown = false
let pressed = false // 鼠标在列表上按下还没松开；这时重画会丢掉这次点击
let renaming = false // 正在侧边栏里改名，先不重画列表

const send = (name, arg = null) => window.ipc.postMessage(JSON.stringify({ do: name, arg }))
const current = () => state.items.find((m) => m.id === state.selected)
function el(tag, props = {}, ...kids) {
  const node = Object.assign(document.createElement(tag), props)
  node.append(...kids)
  return node
}
function say(text) {
  clearTimeout(noteTimer)
  noteText = text
  noteTimer = setTimeout(() => { noteText = ''; showNote() }, 8000)
}
// 侧边栏展开时提示在左下角；收起时移到窗口底部，并请主程序让出位置。
function showNote() {
  const text = current()?.rejected ? t('rejected') : noteText || (state.problem ? t(state.problem) : '')
  $('note').textContent = text
  const needed = Boolean(text && state.collapsed)
  if (needed !== noticeShown) { noticeShown = needed; send('notice', needed) }
}

// 主程序每次状态变化都会调用。
window.update = (next) => {
  if (next.bar) window.paint(next.bar)
  // 主程序收起了表单（已保存，或用快捷键切换了邮箱），这里跟着收起。
  if (state.covered && !next.covered) form.hidden = true
  state = next
  if (next.lang !== lang) { lang = next.lang; translate() }
  if (next.error && !form.hidden) $('error').textContent = t(next.error)
  else if (next.error) say(t(next.error))
  if (next.note) say(t(next.note[0]) + next.note[1])
  render()
}

function render() {
  document.body.classList.toggle('narrow', Boolean(state.collapsed))
  if (!resizing) setWidth(state.width)
  if (!renaming && !pressed) renderList()
  tip($('collapse'), state.collapsed ? 'expand' : 'collapse')
  const item = current()
  document.querySelectorAll('[data-do]').forEach((b) => { b.hidden = item?.mode !== 'inside' })
  $('edit').hidden = !item
  $('update').hidden = !state.update
  if (state.update) {
    $('update').lastChild.textContent = t('update')(state.update)
    $('update').title = state.collapsed ? `${t('update')(state.update)}\n${t('updateTip')}` : t('updateTip')
    $('update').ariaLabel = t('update')(state.update)
  }
  $('add').hidden = !state.items.length // 首页已有同样的按钮
  $('panel').hidden = !form.hidden
  $('site').hidden = !item?.site || state.covered
  $('siteLabel').textContent = t('site')
  $('siteHost').textContent = item?.site ?? ''
  $('stuck').textContent = t('stuck')
  showNote()
  panel(item)
}
// 设置里调整顺序时，侧边栏先显示调整后的样子。规则与主程序的 move_by 相同。
function arranged(steps = moved) {
  const items = [...state.items]
  if (form.hidden || !editing) return items
  for (let n = Math.abs(steps); n > 0; n--) {
    const from = items.findIndex((m) => m.id === editing)
    const near = (m) => m.rare === items[from].rare && (m.rare || m.group === items[from].group)
    let to = from + Math.sign(steps)
    while (items[to] && !near(items[to])) to += Math.sign(steps)
    if (from < 0 || !items[to]) break
    ;[items[from], items[to]] = [items[to], items[from]]
  }
  return items
}
function shift(by) {
  const order = (steps) => arranged(steps).map((m) => m.id).join()
  if (order(moved + by) !== order(moved)) moved += by
  renderList()
}
function renderList() {
  const focused = document.activeElement?.dataset?.id
  const items = arranged()
  const usual = items.filter((m) => !m.rare)
  const rare = items.filter((m) => m.rare)
  const groups = [...new Set(usual.map((m) => m.group))]
  // 折叠时只留下正在看的那个。
  $('rare').hidden = !rare.length
  $('rareToggle').ariaExpanded = String(state.rareOpen)
  tip($('rareToggle'), 'rare')
  $('rareList').replaceChildren(...rare.filter((m) => state.rareOpen || m.id === state.selected).map(row))
  $('list').replaceChildren(...groups.flatMap((g) => [heading(g), ...usual.filter((m) => m.group === g).map(row)]))
  if (focused) document.querySelector(`[data-id="${focused}"]`)?.focus()
}
function heading(g) {
  const b = el('button', { textContent: groupName(g), title: t('renameGroup') })
  b.onclick = () => rename(b, groupName(g), 20, (to) => send('renameGroup', { from: g, to }))
  return el('h2', {}, b)
}
// 按看到的字截取，一个表情算一个字。
const short = (text) => [...new Intl.Segmenter().segment(text.trim())].slice(0, 2).map((s) => s.segment).join('')
// 自己填的角标优先；否则图标相同的邮箱各给一个不重复的标记。
function initial(m) {
  if (m.badge) return m.badge
  const same = state.items.filter((x) => x.type === m.type && (m.type !== 'custom' || x.url === m.url))
  if (same.length < 2) return ''
  const names = same.map((x) => [...x.name])
  let i = 0
  while (names.every((n) => i < n.length && n[i] === names[0][i])) i++
  // 先用第一个不同的字；有重复，再用不同的那个词的前两个字。
  const words = same.map((x) => x.name.split(/\s+/).filter(Boolean))
  const own = words.map((list) => list.filter((w) => !words.every((other) => other.includes(w))))
  const one = names.map((n) => n.slice(i).find((c) => c.trim()) ?? n[0])
  const two = own.map((list, n) => (list.length > 1 ? [...list[0]][0] + [...list.at(-1)][0] : [...(list[0] ?? names[n].join(''))].slice(0, 2).join('')))
  const at = same.indexOf(m)
  const taken = same.filter((x) => x.badge).map((x) => x.badge.toUpperCase())
  for (const labels of [one, two]) {
    const upper = labels.map((l) => l.toUpperCase())
    const used = [...upper.filter((_, n) => !same[n].badge), ...taken]
    if (new Set(used).size === used.length) return upper[at]
  }
  // 名称也分不开，就按顺序用字母。不用数字，免得看成未读数。
  const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].filter((l) => !taken.includes(l))
  return letters[at] ?? String(at + 1)
}
// 展开时名称就能分清，只有重名的才需要标记。
function twin(m) {
  const name = (x) => x.name.trim().toLowerCase()
  return state.items.some((x) => x.id !== m.id && name(x) === name(m)) ? initial(m) : ''
}
function row(m) {
  const mark = el('span', { className: 'mark' }, el('i'))
  // 网站自己的图标；取不到时只显示色点。
  if (m.icon != null) mark.prepend(el('img', { src: `/icon/${m.id}?${m.icon}`, alt: '', draggable: false, onerror: (e) => e.target.replaceWith(el('i')) }))
  const letter = state.collapsed ? initial(m) : ''
  if (m.icon != null && !letter) mark.lastChild.remove()
  if (letter) { mark.lastChild.textContent = letter; mark.classList.add('lettered') }
  const tag = state.collapsed ? '' : twin(m)
  const title = state.collapsed ? m.name : `${m.name}\n${t('renameName')}`
  const b = el('button', { className: m.loading ? 'box loading' : 'box', title, ariaLabel: tag ? `${m.name} ${tag}` : m.name }, mark, el('span', { className: 'name', textContent: m.name }))
  if (tag) b.append(el('span', { className: 'tag', textContent: tag }))
  b.style.setProperty('--c', m.color)
  b.dataset.id = m.id
  b.setAttribute('aria-current', String(m.id === state.selected))
  b.onclick = (e) => {
    if (e.detail === 2 && !state.collapsed) return rename(b, m.name, 40, (name) => send('rename', { id: m.id, name }))
    if (e.detail > 1) return
    form.hidden = true
    send('select', m.id)
    clearTimeout(enterTimer)
    enterTimer = setTimeout(() => send('enter'), 500)
  }
  return b
}
// 就地改名：回车或点别处保存，Esc 取消。
function rename(node, value, max, save) {
  if (renaming) return
  renaming = true
  clearTimeout(enterTimer)
  send('focus')
  const box = el('input', { className: 'rename', value, maxLength: max, ariaLabel: t('name') })
  let over = false
  const finish = (keep) => {
    if (over) return
    over = true
    renaming = false
    const next = box.value.trim()
    if (keep && next && next !== value) save(next)
    renderList()
  }
  box.onkeydown = (e) => {
    e.stopPropagation()
    if (e.isComposing || e.keyCode === 229) return
    if (e.key === 'Enter') finish(true)
    if (e.key === 'Escape') finish(false)
  }
  box.onblur = () => finish(true)
  node.replaceWith(box)
  box.focus()
  box.select()
}
function panel(item) {
  const icon = item?.icon != null ? [el('img', { src: `/icon/${item.id}?${item.icon}`, alt: '', draggable: false, onerror: (e) => e.target.remove() })]
    : item ? [] : [el('img', { className: 'app', src: '/app-icon.png', alt: '', draggable: false })]
  const show = (title, text, label, fn) => $('panel').replaceChildren(...icon, el('h1', { textContent: title }), el('p', { textContent: text }), el('button', { className: 'primary', textContent: label, onclick: fn }))
  if (!item) show(t('welcome'), t('welcomeText'), t('add'), () => openForm())
  else if (item.mode === 'browser') show(item.name, t('chromeText'), t('openWindow'), () => send('browser'))
  else if (item.failed) show(t('failed'), t('failedText'), t('retry'), () => send('reload'))
  else $('panel').replaceChildren()
}

// ---------- 添加和设置 ----------
COLORS.forEach((c, i) => {
  const input = el('input', { type: 'radio', name: 'color', value: c, ariaLabel: `${i + 1}` })
  input.style.setProperty('--c', c)
  $('colors').append(el('label', {}, input))
})
const input = (name) => form.elements.namedItem(name)
function syncType() {
  const type = input('type').value
  $('urlField').hidden = type !== 'custom'
  if (editing || touched) return
  const [name, group] = t('preset')[type]
  // 已有同名的，就带上编号，方便分清。
  let number = 1
  while (name && state.items.some((m) => m.name === (number > 1 ? `${name} ${number}` : name))) number++
  ;[input('name').value, input('group').value] = [number > 1 ? `${name} ${number}` : name, group]
}
function formText() {
  $('formTitle').textContent = t(editing ? 'settings' : 'add')
  $('save').textContent = t(editing ? 'save' : 'addShort')
  $('remove').textContent = t($('remove').className === 'sure' ? 'removeSure' : 'remove')
}
window.openForm = (item) => {
  editing = item?.id ?? null
  touched = false
  moved = 0
  form.reset()
  $('error').textContent = ''
  $('remove').className = ''
  formText()
  $('remove').hidden = !item
  $('order').hidden = !item
  $('badgeField').hidden = !item
  input('type').value = item?.type ?? 'work'
  input('color').value = item?.color ?? COLORS[state.items.length % COLORS.length]
  if (item) {
    input('name').value = item.name
    input('group').value = groupName(item.group)
    input('badge').value = item.badge
    input('url').value = item.type === 'custom' ? item.url : ''
    input('rare').checked = item.rare
    input('browser').checked = item.mode === 'browser'
  }
  const groups = [...new Set(['工作', '个人', ...state.items.map((m) => m.group)])]
  $('groups').replaceChildren(...groups.map((g) => el('option', { value: groupName(g) })))
  syncType()
  form.hidden = false
  $('panel').hidden = true
  send('cover', true)
}
function closeForm() { form.hidden = true; send('cover', false); render() }

form.addEventListener('change', (e) => { if (e.target.name === 'type') syncType() })
input('name').addEventListener('input', () => { touched = true })
input('group').addEventListener('input', () => { touched = true })
input('badge').addEventListener('change', (e) => { e.target.value = short(e.target.value) })
form.addEventListener('submit', (e) => {
  e.preventDefault()
  $('error').textContent = ''
  const v = (n) => input(n).value
  const data = { type: v('type'), url: v('url'), name: v('name'), group: v('group'), color: v('color'), badge: short(v('badge')), rare: input('rare').checked, mode: input('browser').checked ? 'browser' : 'inside' }
  send(editing ? 'update' : 'add', editing ? { id: editing, by: moved, ...data } : data)
})
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !e.isComposing && !form.hidden) closeForm()
})
for (const list of ['list', 'rareList']) $(list).addEventListener('mousedown', () => { pressed = true })
$('rareToggle').onclick = () => send('rareOpen', !state.rareOpen)
window.addEventListener('mouseup', () => setTimeout(() => { if (pressed) { pressed = false; render() } }))
$('collapse').onclick = () => send('collapse')
$('cancel').onclick = closeForm
$('update').onclick = () => send('download')
$('stuck').onclick = () => send('useBrowser')
$('add').onclick = () => openForm()
$('edit').onclick = () => openForm(current())
$('up').onclick = () => shift(-1)
$('down').onclick = () => shift(1)
$('remove').onclick = () => {
  if ($('remove').className !== 'sure') {
    $('remove').className = 'sure'
    formText()
    $('error').textContent = t('removeHint')
    return
  }
  form.hidden = true
  send('remove', editing)
}
document.querySelectorAll('[data-do]').forEach((b) => { b.onclick = () => send(b.dataset.do) })

// 拖动侧边栏右边缘调整宽度。范围与主程序一致。
function setWidth(w) { document.body.style.setProperty('--w', `${w}px`) }
$('edge').onpointerdown = (e) => {
  if (e.button !== 0) return
  resizing = true
  $('edge').setPointerCapture(e.pointerId)
  // 按住的位置离边缘有一点距离，减掉它，免得一按就跳。
  const gap = $('side').offsetWidth - e.clientX
  let width = null
  let frame = 0
  $('edge').onpointermove = (move) => {
    const next = Math.round(Math.min(320, Math.max(168, move.clientX + gap)))
    if (next === width || (width === null && next === state.width)) return
    width = next
    frame ||= requestAnimationFrame(() => { frame = 0; setWidth(width); send('width', width) })
  }
  $('edge').onpointerup = $('edge').onpointercancel = () => {
    $('edge').onpointermove = $('edge').onpointerup = $('edge').onpointercancel = null
    cancelAnimationFrame(frame)
    resizing = false
    if (width !== null) { setWidth(width); send('width', width); send('widthDone') }
  }
}
$('edge').ondblclick = () => { send('width'); send('widthDone') }

// 左侧空白处可以拖动窗口，双击放大。Windows 上只有最上面一条可以，网页上方那段也可以。
for (const place of ['side', 'top']) $(place).addEventListener('mousedown', (e) => {
  if (windows && e.clientY >= 40) return
  if (e.button !== 0 || e.target.closest('button, #edge')) return
  send(e.detail === 2 ? 'zoom' : 'drag')
})
$('menu').hidden = $('top').hidden = $('grip').hidden = !windows
$('minimize').onclick = () => send('minimize')
$('maximize').onclick = () => send('zoom')
$('close').onclick = () => send('quit')
$('grip').onmousedown = (e) => { if (e.button === 0) send('stretch') }
// 网页上方那段标题栏，颜色由主程序从网页读来。
window.paint = ({ color, dark, maximized }) => {
  const top = $('top')
  top.style.background = color ? `rgb(${color})` : ''
  top.className = [color && (dark ? 'dark' : 'light'), maximized && 'full'].filter(Boolean).join(' ')
  $('grip').hidden = maximized
  $('maximize').dataset.tip = maximized ? 'restore' : 'maximize'
  tip($('maximize'), $('maximize').dataset.tip)
}
$('menu').onclick = () => { const r = $('menu').getBoundingClientRect(); send('menu', [r.left, r.bottom + 4]) }
send('ready')
