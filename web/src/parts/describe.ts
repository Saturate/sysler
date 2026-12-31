import { plural, t } from '@lingui/core/macro'
import type { RepeatRule, Unit, WeekdayName } from '../api/schema'
import { dateLocale } from '../look/language'
import { addDays, written } from './dates'

export const WEEKDAYS: readonly WeekdayName[] = [
  'monday',
  'tuesday',
  'wednesday',
  'thursday',
  'friday',
  'saturday',
  'sunday',
]

export function capitalised(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1)
}

export function listed(words: readonly string[]): string {
  return new Intl.ListFormat(dateLocale(), { type: 'conjunction' }).format(words)
}

const A_MONDAY = '2024-01-01'
const LEAP_YEAR = 2024

export function weekdayName(day: WeekdayName, length: 'long' | 'short' | 'narrow' = 'long'): string {
  return written(addDays(A_MONDAY, WEEKDAYS.indexOf(day)), { weekday: length })
}

function dayAndMonth(day: number, month: number): string {
  const [paddedMonth, paddedDay] = [month, day].map((part) => String(part).padStart(2, '0'))
  return written(`${LEAP_YEAR}-${paddedMonth}-${paddedDay}`, { day: 'numeric', month: 'long' })
}

function afterItIsDone(every: number, unit: Unit): string {
  switch (unit) {
    case 'days':
      return plural(every, { one: '# day after it is done', other: '# days after it is done' })
    case 'weeks':
      return plural(every, { one: '# week after it is done', other: '# weeks after it is done' })
    case 'months':
      return plural(every, { one: '# month after it is done', other: '# months after it is done' })
    case 'years':
      return plural(every, { one: '# year after it is done', other: '# years after it is done' })
  }
}

export function describeRepeat(rule: RepeatRule): string {
  if (rule.from === 'completion') return afterItIsDone(rule.every, rule.unit)
  const { every, cadence } = rule
  switch (cadence.type) {
    case 'daily':
      return every === 1 ? t`every day` : t`every ${every} days`
    case 'weekly': {
      const days = listed(cadence.days.map((day) => weekdayName(day)))
      return every === 1 ? t`every ${days}` : t`every ${every} weeks on ${days}`
    }
    case 'monthly_on': {
      const { day } = cadence
      return every === 1 ? t`every month on day ${day}` : t`every ${every} months on day ${day}`
    }
    case 'monthly_on_last_day':
      return every === 1 ? t`every month on the last day` : t`every ${every} months on the last day`
    case 'yearly_on': {
      const date = dayAndMonth(cadence.day, cadence.month)
      return every === 1 ? t`every year on ${date}` : t`every ${every} years on ${date}`
    }
  }
}
