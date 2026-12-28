import { expect, it } from 'vitest'
import type { Event } from '../api/schema'
import { isAllDay, placeOnRail } from './rail'

const DAY = '2026-12-28'

function event(from: string, to: string, starts = DAY, ends = DAY): Event {
  return { calendar: 'c', is_private: false, starts: { date: starts, time: from }, ends: { date: ends, time: to } }
}

function lanes(events: readonly Event[]): number[][] {
  return placeOnRail(events, DAY).placed.map(({ lane, lanes: of }) => [lane, of])
}

it('puts events that overlap next to each other, so none is hidden', () => {
  expect(lanes([event('09:00', '10:00'), event('09:30', '11:00'), event('12:00', '13:00')])).toEqual([
    [0, 2],
    [1, 2],
    [0, 1],
  ])
  expect(lanes([event('09:00', '10:00'), event('10:00', '11:00')])).toEqual([
    [0, 1],
    [0, 1],
  ])
})

it('keeps an event from last night or into tomorrow inside the day', () => {
  const { placed } = placeOnRail([event('22:00', '08:00', '2026-12-27'), event('23:00', '02:00', DAY, '2026-12-29')], DAY)
  expect(placed.map(({ from, to }) => [from, to])).toEqual([
    [0, 8],
    [23, 24],
  ])
})

it('starts at seven unless something is earlier', () => {
  expect(placeOnRail([event('09:00', '10:00')], DAY).start).toBe(7)
  expect(placeOnRail([event('05:30', '06:00')], DAY).start).toBe(5)
})

it('treats an event that covers the whole day as an all day event', () => {
  expect(isAllDay(event('10:00', '10:00', '2026-12-27', '2026-12-29'), DAY)).toBe(true)
  expect(isAllDay(event('10:00', '11:00'), DAY)).toBe(false)
})
