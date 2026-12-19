import test from 'node:test'
import assert from 'node:assert/strict'
import { record, rectangle, instruction, hotkey, modes, initialKeys, labels } from '../src/core.js'
test('clipboard ignores blanks and oversize entries', () => {
  assert.deepEqual(record([], '  '), [])
  assert.deepEqual(record([], 'x'.repeat(16001)), [])
})
test('clipboard preserves favorites, deduplicates and caps at 80', () => {
  let list = record([], 'one')
  list[0].star = true
  for (let i = 0; i < 100; i++) list = record(list, String(i))
  list = record(list, 'one')
  assert.equal(list.length, 80)
  assert.equal(list[0].star, true)
  assert.equal(list.filter((c) => c.text === 'one').length, 1)
  assert.equal(list[1].text, '99')
})
test('direction independent crop coordinates', () => {
  const a = { x: 250, y: 100 },
    b = { x: 20, y: 150 }
  assert.deepEqual(rectangle(a, b), rectangle(b, a))
  assert.deepEqual(rectangle(a, b), { x: 20, y: 100, w: 230, h: 50 })
})
test('built-in and user instructions', () => {
  assert.match(instruction(0, '自动检测', '中英互译'), /中文为主/)
  assert.match(instruction(0, '英语', '日语'), /英语文本翻译成日语/)
  assert.equal(instruction(3), modes[3][1])
  assert.equal(instruction(-1, null, null, { prompt: 'custom' }), 'custom')
})
test('no unmodified letters can be registered', () => {
  assert.equal(hotkey({ code: 'KeyA' }), null)
  assert.equal(hotkey({ code: 'KeyA', ctrlKey: true, altKey: true }), 'Ctrl+Alt+A')
  assert.equal(hotkey({ key: 'Backspace' }), '')
  assert.equal(new Set(initialKeys).size, labels.length)
})

import { unpackShot } from '../src/core.js'
test('capture keeps exact RGBA bytes and avoids an extra bitmap copy', () => {
  const frame = new Uint8Array([2, 0, 0, 0, 1, 0, 0, 0, 255, 0, 0, 255, 0, 100, 50, 255])
  const shot = unpackShot(frame.buffer)
  assert.equal(shot.w, 2)
  assert.equal(shot.h, 1)
  assert.equal(shot.data.buffer, frame.buffer)
  assert.deepEqual([...shot.data], [255, 0, 0, 255, 0, 100, 50, 255])
})
test('invalid or incomplete capture buffers are rejected', () => {
  for (const raw of [[], [1, 0, 0, 0, 1, 0, 0, 0], new Uint8Array(20).fill(255), new Uint8Array(8)])
    assert.throws(() => unpackShot(raw))
})

import { labelLayout } from '../src/core.js'
test('label starts at the click, with explicit line breaks and a blank editing line', () => {
  const pos = { x: 25, y: 33 }
  const layout = labelLayout(pos, '工作\n\nOK', 20, 320, 180, s => s.length * 20)
  assert.deepEqual(layout, { x: 25, y: 33, w: 43, h: 78, lines: ['工作', '', 'OK'], lineHeight: 26 })
  assert.deepEqual(pos, { x: 25, y: 33 })
})
test('near the edge, keep the whole label on the image and wrap overlong text', () => {
  const pos = { x: 99, y: 89 }
  const layout = labelLayout(pos, 'abcdef', 20, 100, 90, s => s.length * 20)
  assert.deepEqual(layout.lines, ['abcde', 'f'])
  assert.equal(layout.x + layout.w, 100)
  assert.equal(layout.y + layout.h, 90)
})

import { blockAverages, mosaicRect, brushSegment } from '../src/mosaic.js'
test('mosaic averages every pixel, preserves partial edge blocks and flattens transparency', () => {
  const black = [0,0,0,255], white = [255,255,255,255], red = [200,0,0,255]
  const data = [...black,...white,...red, ...white,...black,...red, ...white,...white,0,0,0,0]
  assert.deepEqual([...blockAverages(data,3,3,2)], [128,128,128,255,...red,...white,...white])
})
test('mosaic handles horizontal lines, clicks at corners and reverse drag', () => {
  assert.deepEqual(mosaicRect({x:8,y:50},{x:90,y:50},20,100,100),{x:8,y:40,w:82,h:20})
  assert.deepEqual(mosaicRect({x:100,y:0},{x:100,y:0},20,100,100),{x:80,y:0,w:20,h:20})
  assert.deepEqual(mosaicRect({x:80,y:90},{x:2,y:4},20,100,100),{x:2,y:4,w:78,h:86})
})
test('mosaic brush covers skipped events including the last partial cell', () => {
  const cells = new Set()
  brushSegment(cells,{x:0,y:5},{x:999,y:5},10,100,5)
  assert.equal(cells.size,200)
  for(let i=0;i<200;i++) assert.ok(cells.has(i))
})
