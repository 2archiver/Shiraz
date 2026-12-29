import assert from 'node:assert/strict'
import test from 'node:test'
import { LogRows, ROWS_IN_A_BLOCK } from '../src/logRows.ts'

// As much of a page as the rows need.
class Node {
  children = []
  parent = null
  constructor(kind) { this.kind = kind }
  get childElementCount() { return this.children.length }
  get firstElementChild() { return this.children[0] ?? null }
  get lastElementChild() { return this.children.at(-1) ?? null }
  append(...nodes) {
    for (const node of nodes) {
      const all = node.kind === 'fragment' ? node.children.splice(0) : [node]
      for (const child of all) child.parent = this
      this.children.push(...all)
    }
  }
  remove() { this.parent.children.splice(this.parent.children.indexOf(this), 1) }
}
globalThis.document = { createElement: kind => new Node(kind), createDocumentFragment: () => new Node('fragment') }

const row = n => Object.assign(new Node('row'), { n })
const shown = output => output.children.flatMap(block => block.children.map(child => child.n))
const numbers = (from, to) => Array.from({ length: to - from }, (_, i) => from + i)

test('rows keep their order in blocks, and a new line changes the last block only', () => {
  const output = new Node('div')
  const rows = new LogRows(output, row, 1000)
  rows.add(numbers(0, 450))
  assert.deepEqual(output.children.map(b => b.childElementCount), [200, 200, 50])
  const [first, second] = output.children
  rows.add([450])
  rows.add(numbers(451, 620))
  assert.deepEqual(shown(output), numbers(0, 620))
  assert.deepEqual(output.children.map(b => b.childElementCount), [200, 200, 200, 20])
  assert.ok(output.children[0] === first && output.children[1] === second)
  assert.ok(output.children.every(b => b.className === 'log-block'))
  assert.equal(rows.length, 620)
})

test('the newest rows stay, however many come', () => {
  const output = new Node('div')
  const rows = new LogRows(output, row, 1000)
  for (let at = 0; at < 5000; at += 7) rows.add(numbers(at, Math.min(at + 7, 5000)))
  const all = shown(output)
  assert.equal(all.length, rows.length)
  assert.ok(all.length >= 1000 && all.length < 1000 + 2 * ROWS_IN_A_BLOCK, String(all.length))
  assert.deepEqual(all, numbers(5000 - all.length, 5000))
  const once = new Node('div')
  new LogRows(once, row, 1000).add(numbers(0, 9000))
  assert.equal(shown(once).at(-1), 8999)
  assert.ok(shown(once).length < 1400)
})
