import { addDays } from './dates'

const LOCALE = 'en-GB'
const DAYS_IN_A_WEEK = 7
const MONDAY = 1

export interface Period {
  readonly title: string
  readonly days: readonly string[]
  readonly previous: string
  readonly next: string
}

export function dateIn(text: string): string | undefined {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) return undefined
  const moment = new Date(`${text}T00:00:00Z`)
  return Number.isNaN(moment.getTime()) || moment.toISOString().slice(0, 10) !== text ? undefined : text
}

function written(date: string, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(LOCALE, { ...options, timeZone: 'UTC' }).format(new Date(`${date}T00:00:00Z`))
}

function daysFrom(first: string, count: number): readonly string[] {
  return Array.from({ length: count }, (_, position) => addDays(first, position))
}

export function weekFrom(first: string, today: string): Period {
  const last = addDays(first, DAYS_IN_A_WEEK - 1)
  const isSameMonth = first.slice(0, 7) === last.slice(0, 7)
  const from = written(first, isSameMonth ? { day: 'numeric' } : { day: 'numeric', month: 'long' })
  const isThisYear = last.slice(0, 4) === today.slice(0, 4)
  const to = written(last, { day: 'numeric', month: 'long', ...(isThisYear ? {} : { year: 'numeric' }) })
  return {
    title: first === today ? 'This week' : `${from} to ${to}`,
    days: daysFrom(first, DAYS_IN_A_WEEK),
    previous: addDays(first, -DAYS_IN_A_WEEK),
    next: addDays(first, DAYS_IN_A_WEEK),
  }
}

export function monthOf(date: string): Period {
  const first = `${date.slice(0, 7)}-01`
  const next = `${addDays(first, 31).slice(0, 7)}-01`
  const daysBefore = (new Date(`${first}T00:00:00Z`).getUTCDay() - MONDAY + DAYS_IN_A_WEEK) % DAYS_IN_A_WEEK
  const daysInMonth = Number(addDays(next, -1).slice(8))
  const weeks = Math.ceil((daysBefore + daysInMonth) / DAYS_IN_A_WEEK)
  return {
    title: written(first, { month: 'long', year: 'numeric' }),
    days: daysFrom(addDays(first, -daysBefore), weeks * DAYS_IN_A_WEEK),
    previous: `${addDays(first, -1).slice(0, 7)}-01`,
    next,
  }
}
