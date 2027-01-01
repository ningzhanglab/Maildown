// 界面里几个纯函数的检查：node tests/ui.mjs
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const source = readFileSync(new URL('../ui/app.js', import.meta.url), 'utf8')
const cut = (from, to) => source.slice(source.indexOf(from), source.indexOf(to))
const run = new Function('state', 'form', 'editing', `let moved = 0
  ${cut('function initial(m)', 'function row(m)')}
  ${cut('function arranged(', 'function shift(')}
  return { initial, twin, arranged }`)
const badges = (...names) => {
  const items = names.map((n, id) => ({ id, type: 'work', badge: '', ...(typeof n === 'string' ? { name: n } : n) }))
  return items.map(run({ items }, {}, null).initial)
}

assert.deepEqual(badges('School A'), [''])
assert.deepEqual(badges('School A', 'School B'), ['A', 'B'])
assert.deepEqual(badges('School A', 'School B', 'School Boston'), ['A', 'B', 'BO'])
assert.deepEqual(badges('Work Outlook', 'Work Outlook'), ['A', 'B'])
assert.deepEqual(badges('学校本科', '学校研究生院'), ['本', '研'])
assert.deepEqual(badges('UCLA', 'UC Berkeley'), ['L', 'B'])
const tags = (...names) => { const items = names.map((name, id) => ({ id, name, type: 'gmail', badge: '' })); return items.map(run({ items }, {}, null).twin) }
assert.deepEqual(tags('Gmail', 'gmail ', 'Work'), ['A', 'B', ''])
assert.deepEqual(tags('Gmail', 'Work'), ['', ''])
for (const names of [['Outlook', 'Outlook 2'], ['a', 'a', 'b'], [{ name: 'x', badge: 'B' }, 'y', 'y'], [{ name: 'x', badge: 'B' }, 'School A', 'School B']]) {
  const found = badges(...names)
  assert.equal(new Set(found).size, found.length, String(found))
}

const items = [['a', 'W'], ['b', 'P'], ['c', 'W'], ['d', 'W', true], ['e', 'P', true]].map(([id, group, rare = false]) => ({ id, group, rare }))
const order = (id, steps) => run({ items }, { hidden: false }, id).arranged(steps).map((m) => m.id).join('')
assert.equal(order('a', 1), 'cbade')
assert.equal(order('a', 5), 'cbade')
assert.equal(order('b', -1), 'abcde')
assert.equal(order('e', -1), 'abced')
console.log('ui: ok')
