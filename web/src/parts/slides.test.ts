import { expect, it } from 'vitest'
import { slidesBetween, type Spot } from './slides'

const at = (y: number, more: Partial<Spot> = {}): Spot => ({ x: 0, y, inside: undefined, isHeld: false, ...more })
const spots = (entries: Readonly<Record<string, Spot>>) => new Map(Object.entries(entries))
const slides = (before: ReadonlyMap<string, Spot>, after: ReadonlyMap<string, Spot>) =>
  Object.fromEntries(slidesBetween(before, after))

it('what moved slides from where it was, and what is new appears', () => {
  const before = spots({ a: at(0), b: at(50) })
  const after = spots({ new: at(0), a: at(50), b: at(100) })
  expect(slides(before, after)).toEqual({
    new: 'appears',
    a: { x: 0, y: -50 },
    b: { x: 0, y: -50 },
  })
})

it('the rest closes the gap when one disappears', () => {
  expect(slides(spots({ a: at(0), b: at(50) }), spots({ b: at(0) }))).toEqual({ b: { x: 0, y: 50 } })
})

it('nothing slides when everything moved together, as when a notice appears above it', () => {
  expect(slides(spots({ a: at(0), b: at(50) }), spots({ a: at(40), b: at(90) }))).toEqual({})
})

it('nothing slides when the whole content is new, as when another board opens', () => {
  expect(slides(spots({ a: at(0) }), spots({ b: at(0), c: at(50) }))).toEqual({})
  expect(slides(new Map(), spots({ b: at(0) }))).toEqual({})
})

it('a card slides along with its column and not a second time by itself', () => {
  const inside = 'column'
  const before = spots({ column: at(0), card: at(10, { inside }), other: at(0, { x: 300 }) })
  const after = spots({ column: at(0, { x: 300 }), card: at(10, { x: 300, inside }), other: at(0) })
  expect(slides(before, after)).toEqual({ column: { x: -300, y: 0 }, other: { x: 300, y: 0 } })
})

it('a card in a new column appears with the column and not by itself', () => {
  const before = spots({ a: at(0) })
  const after = spots({ a: at(0), column: at(0, { x: 300 }), card: at(10, { x: 300, inside: 'column' }) })
  expect(slides(before, after)).toEqual({ column: 'appears' })
})

it('a card that was let go lands from where it was held', () => {
  const before = spots({ a: at(0), held: at(80, { x: 200, isHeld: true }) })
  expect(slides(before, spots({ a: at(0), held: at(50) }))).toEqual({ held: { x: 200, y: 30 } })
})

it('nothing slides for something that is being held', () => {
  const before = spots({ a: at(0), held: at(80, { isHeld: true }) })
  expect(slides(before, spots({ a: at(0), held: at(50, { isHeld: true }) }))).toEqual({})
})
