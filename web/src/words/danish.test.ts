import { i18n } from '@lingui/core'
import { afterAll, beforeAll, expect, it } from 'vitest'
import type { RepeatRule } from '../api/schema'
import { describeDue, eventLabel, lateBy, longDate, shortDate, weekdayAndDate } from '../parts/dates'
import { describeRepeat } from '../parts/describe'
import { monthOf, weekFrom } from '../parts/period'
import { messages } from './da.po'

const ZONE = 'Europe/Copenhagen'
const TODAY = '2027-01-05'

beforeAll(() => {
  i18n.loadAndActivate({ locale: 'da', messages })
})

afterAll(() => {
  i18n.loadAndActivate({ locale: 'en', messages: {} })
})

it('writes dates the Danish way', () => {
  expect(longDate(TODAY)).toMatch(/^tirsdag (den )?5\. januar$/)
  expect(shortDate(TODAY)).toBe('5. jan.')
  expect(weekdayAndDate(TODAY)).toEqual({ weekday: 'tirsdag', date: '5. januar' })
  expect(weekFrom('2027-01-11', TODAY).title).toBe('11. til 17. januar')
  expect(monthOf('2027-02-01').title).toBe('Februar 2027')
  expect(lateBy('2027-01-04', TODAY)).toBe('1 dag over tid')
  expect(lateBy('2027-01-01', TODAY)).toBe('4 dage over tid')
  expect(describeDue({ date: '2027-01-06', time: '18:00:00', zone: ZONE }, TODAY, ZONE)).toBe('i morgen kl. 18:00')
})

it('says when an event is', () => {
  const event = { calendar: 'home', is_private: false }
  const at = (time: string) => ({ date: TODAY, time })
  expect(eventLabel({ ...event, starts: at('09:30:00'), ends: at('12:00:00') }, TODAY)).toBe('09:30 til 12:00')
})

it.each<[RepeatRule, string]>([
  [{ from: 'due', every: 1, cadence: { type: 'daily' } }, 'hver dag'],
  [{ from: 'due', every: 2, cadence: { type: 'daily' } }, 'hver 2. dag'],
  [{ from: 'due', every: 1, cadence: { type: 'weekly', days: ['monday', 'thursday'] } }, 'hver mandag og torsdag'],
  [{ from: 'due', every: 2, cadence: { type: 'weekly', days: ['tuesday'] } }, 'tirsdag hver 2. uge'],
  [{ from: 'due', every: 1, cadence: { type: 'monthly_on', day: 15 } }, 'hver måned den 15.'],
  [{ from: 'due', every: 3, cadence: { type: 'monthly_on_last_day' } }, 'den sidste dag i hver 3. måned'],
  [{ from: 'due', every: 1, cadence: { type: 'yearly_on', day: 29, month: 2 } }, 'hvert år den 29. februar'],
  [{ from: 'completion', every: 3, unit: 'months' }, '3 måneder efter den er færdig'],
])('%o repeats "%s"', (rule, sentence) => {
  expect(describeRepeat(rule)).toBe(sentence)
})
