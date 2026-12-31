import { expect, it } from 'vitest'
import type { Event, Moment } from '../api/schema'
import { briefDue, dueLabel, eventLabel, lateBy, longDate } from './dates'

const HERE = 'Europe/Copenhagen'
const TODAY = '2026-12-28'

function from(starts: Moment, ends: Moment): Event {
  return { calendar: 'calendar', starts, ends, is_private: false }
}

it('names a day without moving it across a time zone', () => {
  expect(longDate(TODAY)).toBe('Monday 28 December')
})

it('shows the day of a task only when it is another day', () => {
  expect(dueLabel({ date: TODAY, time: '08:00:00', zone: HERE }, TODAY, HERE)).toBe('08:00')
  expect(dueLabel({ date: '2026-12-25', time: null, zone: HERE }, TODAY, HERE)).toBe('25 Dec')
  expect(dueLabel({ date: TODAY, time: null, zone: HERE }, TODAY, HERE)).toBe('')
})

it('names the year of a day only when it could be mistaken', () => {
  const brief = (date: string) => briefDue({ date, time: null, zone: HERE }, TODAY, HERE)
  expect(brief('2027-01-03')).toBe('Sun 3 Jan')
  expect(brief('2024-03-03')).toContain('2024')
  expect(brief('2028-01-03')).toContain('2028')
})

it('says which time zone a time belongs to when it is not the one here', () => {
  expect(dueLabel({ date: TODAY, time: '08:00:00', zone: 'Asia/Tokyo' }, TODAY, HERE)).toBe('08:00 (Asia/Tokyo)')
})

it('shows only the part of an event that falls on the day', () => {
  const yesterday = { date: '2026-12-27', time: '22:00:00' }
  const morning = { date: TODAY, time: '09:30:00' }
  const noon = { date: TODAY, time: '12:00:00' }
  const tomorrow = { date: '2026-12-29', time: '02:00:00' }
  expect(eventLabel(from(morning, noon), TODAY)).toBe('09:30 to 12:00')
  expect(eventLabel(from(yesterday, noon), TODAY)).toBe('Until 12:00')
  expect(eventLabel(from(noon, tomorrow), TODAY)).toBe('From 12:00')
  expect(eventLabel(from(yesterday, tomorrow), TODAY)).toBe('All day')
  expect(eventLabel(from({ date: TODAY, time: null }, { date: '2026-12-29', time: null }), TODAY)).toBe('All day')
})

it('counts late days over a daylight saving change', () => {
  expect(lateBy('2027-03-27', '2027-03-29')).toBe('2 days late')
  expect(lateBy('2027-03-28', '2027-03-29')).toBe('1 day late')
  expect(lateBy('2027-03-29', '2027-03-29')).toBeUndefined()
})
