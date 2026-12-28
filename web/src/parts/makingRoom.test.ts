import { expect, it } from 'vitest'
import { isSameOrder, shiftsFor } from './makingRoom'

const ORDER = [
  { place: 'todo', items: ['a', 'b', 'c', 'd'] },
  { place: 'doing', items: ['x', 'y'] },
]

it.each([
  ['further down its own column', 'a', { place: 'todo', before: 'c' }, { b: -1, c: -1 }],
  ['further up its own column', 'd', { place: 'todo', before: 'b' }, { b: 1, c: 1 }],
  ['to the end of its own column', 'b', { place: 'todo' }, { c: -1, d: -1 }],
  ['between the cards of another column', 'c', { place: 'doing', before: 'y' }, { d: -1, y: 1 }],
  ['to the end of another column', 'a', { place: 'doing' }, { b: -1, c: -1, d: -1 }],
  ['nowhere', 'b', { place: 'todo', before: 'b' }, {}],
])('the others make room for a card that goes %s', (_, moving, spot, expected) => {
  expect(Object.fromEntries(shiftsFor(ORDER, moving, spot))).toEqual(expected)
})

it('nothing shifts for something that is not in the order, like the days of the week', () => {
  expect(shiftsFor([], 'a', { place: '2027-01-05' }).size).toBe(0)
})

it('knows when a drop has changed the order', () => {
  expect(isSameOrder(ORDER, structuredClone(ORDER))).toBe(true)
  expect(isSameOrder(ORDER, [{ place: 'todo', items: ['b', 'a', 'c', 'd'] }, ORDER[1] ?? { place: '', items: [] }])).toBe(false)
})
