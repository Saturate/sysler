import { t } from '@lingui/core/macro'
import { addDays, daysBetween, written } from './dates'

const A_MONDAY = '2024-01-01'
const MONDAY = 0
const SATURDAY = 5

function weekdayOf(day: string): number {
  return ((daysBetween(A_MONDAY, day) % 7) + 7) % 7
}

function next(weekday: number, today: string): string {
  return addDays(today, (weekday - weekdayOf(today) + 7) % 7 || 7)
}

export interface DayChoice {
  readonly id: string
  readonly name: string
  readonly note: string
}

export function dayChoices(today: string): readonly DayChoice[] {
  const days = [
    { id: today, name: t`Today` },
    { id: addDays(today, 1), name: t`Tomorrow` },
    ...(weekdayOf(today) >= SATURDAY ? [] : [{ id: next(SATURDAY, today), name: t`This weekend` }]),
    { id: next(MONDAY, today), name: t`Next week` },
  ]
  return days
    .filter(({ id }, place) => days.findIndex((other) => other.id === id) === place)
    .map((day) => ({ ...day, note: written(day.id, { weekday: 'short' }) }))
}
