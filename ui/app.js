const $ = (id) => document.getElementById(id)
const COLORS = ['#5b7f9c', '#b0665c', '#6b8f71', '#b08d4f', '#85719b', '#7c8288']
const TEXT = {
  zh: {
    add: '添加邮箱', back: '后退', reload: '刷新', settings: '邮箱设置', collapse: '收起侧边栏', expand: '展开侧边栏', mailboxes: '邮箱',
    kind: '邮箱类型', work: '学校或单位 Outlook', outlook: '个人 Outlook', custom: '其他网址', url: '网址', name: '名称', group: '分组', color: '颜色',
    chrome: '改用 Chrome 打开', chromeHint: '软件里登录不了时再勾选，会打开单独的窗口。',
    save: '保存', addShort: '添加', cancel: '取消', up: '上移', down: '下移', remove: '删除', removeSure: '确认删除',
    removeHint: '将移除这个邮箱，并清除本机的登录状态。邮件不受影响。',
    welcome: '添加你的邮箱', welcomeText: '每个邮箱打开的都是官方网页，各自独立登录。Maildown 不读取也不保存密码。',
    chromeText: '这个邮箱在单独的 Chrome 窗口里打开。窗口已经打开时，按 Command + Tab 切换过去。', openWindow: '打开窗口',
    failed: '页面没有打开', failedText: '请检查网络，然后重新载入。', retry: '重新载入',
    rejected: 'Google 不允许在这里登录。请在邮箱设置里改用 Chrome 打开。',
    needName: '请填写名称。', needUrl: '请填写完整网址，以 https:// 开头。', badUrl: '网址要以 https:// 开头，并且不能包含密码。',
    noBrowser: '没有找到 Chrome、Edge 或 Brave，请先安装其中一个。', browserFailed: '浏览器没有启动，请重试。', viewFailed: '页面无法创建，请重新打开软件。',
    downloaded: '已存到“下载”：', downloadFailed: '下载没有完成，请重试：',
    preset: { work: ['学校邮箱', '学校'], outlook: ['个人 Outlook', '个人'], gmail: ['个人 Gmail', '个人'], custom: ['', '其他'] }, groups: {},
  },
  en: {
    add: 'Add mailbox', back: 'Back', reload: 'Reload', settings: 'Mailbox settings', collapse: 'Collapse sidebar', expand: 'Expand sidebar', mailboxes: 'Mailboxes',
    kind: 'Mailbox type', work: 'School or work Outlook', outlook: 'Personal Outlook', custom: 'Another website', url: 'Web address', name: 'Name', group: 'Group', color: 'Color',
    chrome: 'Open in Chrome instead', chromeHint: 'Use this if you can’t sign in here. Opens a separate window.',
    save: 'Save', addShort: 'Add', cancel: 'Cancel', up: 'Up', down: 'Down', remove: 'Delete', removeSure: 'Confirm delete',
    removeHint: 'This removes the mailbox and signs it out on this Mac. Your mail is not affected.',
    welcome: 'Add your mailboxes', welcomeText: 'Each mailbox opens its official website with its own sign-in. Maildown never reads or stores your password.',
    chromeText: 'This mailbox opens in its own Chrome window. If it’s already open, press Command + Tab to switch to it.', openWindow: 'Open window',
    failed: 'The page didn’t open', failedText: 'Check your connection, then reload.', retry: 'Reload',
    rejected: 'Google doesn’t allow signing in here. In mailbox settings, choose Open in Chrome instead.',
    needName: 'Enter a name.', needUrl: 'Enter a full web address starting with https://.', badUrl: 'The address must start with https:// and can’t contain a password.',
    noBrowser: 'Chrome, Edge or Brave wasn’t found. Install one of them first.', browserFailed: 'The browser didn’t start. Try again.', viewFailed: 'The page couldn’t be created. Reopen Maildown.',
    downloaded: 'Saved to Downloads: ', downloadFailed: 'Download didn’t finish. Try again: ',
    preset: { work: ['School mail', 'School'], outlook: ['Personal Outlook', 'Personal'], gmail: ['Personal Gmail', 'Personal'], custom: ['', 'Other'] },
    groups: { 学校: 'School', 个人: 'Personal', 其他: 'Other' },
  },
}
let lang = ''
const t = (key) => TEXT[lang || 'zh'][key] ?? key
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
let noteTimer

const send = (name, arg = null) => window.ipc.postMessage(JSON.stringify({ do: name, arg }))
const current = () => state.items.find((m) => m.id === state.selected)
function el(tag, props = {}, ...kids) {
  const node = Object.assign(document.createElement(tag), props)
  node.append(...kids)
  return node
}
function say(text) {
  clearTimeout(noteTimer)
  $('note').textContent = text
  noteTimer = setTimeout(() => { $('note').textContent = '' }, 8000)
}

// 主程序每次状态变化都会调用。
window.update = (next) => {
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
  const focused = document.activeElement?.dataset?.id
  const groups = [...new Set(state.items.map((m) => m.group))]
  $('list').replaceChildren(...groups.flatMap((g) => [el('h2', { textContent: groupName(g) }), ...state.items.filter((m) => m.group === g).map(row)]))
  if (focused) document.querySelector(`[data-id="${focused}"]`)?.focus()
  document.body.classList.toggle('narrow', Boolean(state.collapsed))
  tip($('collapse'), state.collapsed ? 'expand' : 'collapse')
  const item = current()
  document.querySelectorAll('[data-do]').forEach((b) => { b.hidden = item?.mode !== 'inside' })
  $('edit').hidden = !item
  $('panel').hidden = !form.hidden
  if (item?.rejected) { clearTimeout(noteTimer); $('note').textContent = t('rejected') }
  panel(item)
}
function row(m) {
  const mark = el('span', { className: 'mark' }, el('i'))
  // 网站自己的图标；取不到时只显示色点。
  if (m.icon != null) mark.prepend(el('img', { src: `/icon/${m.id}?${m.icon}`, alt: '', draggable: false, onerror: (e) => e.target.remove() }))
  const b = el('button', { className: m.loading ? 'box loading' : 'box', title: m.name, ariaLabel: m.name }, mark, el('span', { className: 'name', textContent: m.name }))
  b.style.setProperty('--c', m.color)
  b.dataset.id = m.id
  b.setAttribute('aria-current', String(m.id === state.selected))
  if (m.unread) b.append(el('span', { className: 'count', textContent: m.unread > 999 ? '999+' : m.unread }))
  b.onclick = () => { form.hidden = true; send('select', m.id) }
  return b
}
function panel(item) {
  const show = (title, text, label, fn) => $('panel').replaceChildren(el('h1', { textContent: title }), el('p', { textContent: text }), el('button', { className: 'primary', textContent: label, onclick: fn }))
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
  if (!editing && !touched) [input('name').value, input('group').value] = t('preset')[type]
}
function formText() {
  $('formTitle').textContent = t(editing ? 'settings' : 'add')
  $('save').textContent = t(editing ? 'save' : 'addShort')
  $('remove').textContent = t($('remove').className === 'sure' ? 'removeSure' : 'remove')
}
window.openForm = (item) => {
  editing = item?.id ?? null
  touched = false
  form.reset()
  $('error').textContent = ''
  $('remove').className = ''
  formText()
  $('manage').hidden = !item
  input('type').value = item?.type ?? 'work'
  input('color').value = item?.color ?? COLORS[state.items.length % COLORS.length]
  if (item) {
    input('name').value = item.name
    input('group').value = groupName(item.group)
    input('url').value = item.type === 'custom' ? item.url : ''
    input('browser').checked = item.mode === 'browser'
  }
  syncType()
  form.hidden = false
  $('panel').hidden = true
  send('cover', true)
}
function closeForm() { form.hidden = true; send('cover', false) }

form.addEventListener('change', (e) => { if (e.target.name === 'type') syncType() })
input('name').addEventListener('input', () => { touched = true })
input('group').addEventListener('input', () => { touched = true })
form.addEventListener('submit', (e) => {
  e.preventDefault()
  $('error').textContent = ''
  const v = (n) => input(n).value
  const data = { type: v('type'), url: v('url'), name: v('name'), group: v('group'), color: v('color'), mode: input('browser').checked ? 'browser' : 'inside' }
  send(editing ? 'update' : 'add', editing ? { id: editing, ...data } : data)
})
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !form.hidden && !e.isComposing) closeForm() })
$('collapse').onclick = () => send('collapse')
$('cancel').onclick = closeForm
$('add').onclick = () => openForm()
$('edit').onclick = () => openForm(current())
$('up').onclick = () => send('move', { id: editing, by: -1 })
$('down').onclick = () => send('move', { id: editing, by: 1 })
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

// 左侧空白处可以拖动窗口，双击放大。
$('side').addEventListener('mousedown', (e) => {
  if (e.button !== 0 || e.target.closest('button')) return
  send(e.detail === 2 ? 'zoom' : 'drag')
})
send('ready')
