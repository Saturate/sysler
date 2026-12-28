import type { RepeatRule, WeekdayName } from '../api/schema'

export const WEEKDAYS: readonly WeekdayName[] = [
  'monday',
  'tuesday',
  'wednesday',
  'thursday',
  'friday',
  'saturday',
  'sunday',
]

const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
]

export function capitalised(word: string): string {
  return word.charAt(0).toUpperCase() + word.slice(1)
}

export function listed(words: readonly string[]): string {
  const last = words.at(-1) ?? ''
  return words.length < 2 ? last : `${words.slice(0, -1).join(', ')} and ${last}`
}

function everyFew(every: number, unit: 'day' | 'week' | 'month' | 'year'): string {
  return every === 1 ? `every ${unit}` : `every ${every} ${unit}s`
}

export function describeRepeat(rule: RepeatRule): string {
  if (rule.from === 'completion') {
    const { every, unit } = rule
    return `${every} ${every === 1 ? unit.slice(0, -1) : unit} after it is done`
  }
  const { every, cadence } = rule
  switch (cadence.type) {
    case 'daily':
      return everyFew(every, 'day')
    case 'weekly': {
      const days = listed(cadence.days.map(capitalised))
      return every === 1 ? `every ${days}` : `${everyFew(every, 'week')} on ${days}`
    }
    case 'monthly_on':
      return `${everyFew(every, 'month')} on day ${cadence.day}`
    case 'monthly_on_last_day':
      return `${everyFew(every, 'month')} on the last day`
    case 'yearly_on':
      return `${everyFew(every, 'year')} on ${cadence.day} ${MONTHS[cadence.month - 1] ?? ''}`
  }
}
