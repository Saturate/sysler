import type { Due, Event, Moment } from '../api/schema'

const LOCALE = 'en-GB'

export function longDate(date: string): string {
  return new Intl.DateTimeFormat(LOCALE, { weekday: 'long', day: 'numeric', month: 'long', timeZone: 'UTC' }).format(
    new Date(`${date}T00:00:00Z`),
  )
}

export function shortDate(date: string): string {
  return new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short', timeZone: 'UTC' }).format(
    new Date(`${date}T00:00:00Z`),
  )
}

export function clock(time: string): string {
  return time.slice(0, 5)
}

const DAY_MS = 86_400_000

export function daysBetween(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS)
}

export function addDays(date: string, days: number): string {
  return new Date(Date.parse(`${date}T00:00:00Z`) + days * DAY_MS).toISOString().slice(0, 10)
}

export function dayIn(zone: string): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: zone, dateStyle: 'short' }).format(new Date())
}

export function isOnDay({ starts, ends }: Event, day: string): boolean {
  const isMoment = starts.date === ends.date && starts.time === ends.time
  const endsAtMidnight = !isMoment && ends.time != null && clock(ends.time) === '00:00'
  return starts.date <= day && (endsAtMidnight ? ends.date > day : ends.date >= day)
}

export function lateBy(due: string, today: string): string | undefined {
  const days = daysBetween(due, today)
  if (days <= 0) return undefined
  return days === 1 ? '1 day late' : `${days} days late`
}

export function weekdayAndDate(date: string): { readonly weekday: string; readonly date: string } {
  const [weekday = '', ...rest] = longDate(date).split(' ')
  return { weekday, date: rest.join(' ') }
}

export function dueLabel(due: Due, today: string, zone: string): string {
  const parts = [
    ...(due.date === today ? [] : [shortDate(due.date)]),
    ...(due.time == null ? [] : [clock(due.time)]),
    ...(due.time == null || due.zone === zone ? [] : [`(${due.zone})`]),
  ]
  return parts.join(' ')
}

export function describeDue(due: Due, today: string, zone: string): string {
  const days = daysBetween(today, due.date)
  const near = ['today', 'tomorrow'][days]
  const year = due.date.slice(0, 4) === today.slice(0, 4) ? '' : ` ${due.date.slice(0, 4)}`
  const time = due.time == null ? '' : ` at ${clock(due.time)}`
  const elsewhere = due.time == null || due.zone === zone ? '' : ` (${due.zone})`
  return `${near ?? longDate(due.date) + year}${time}${elsewhere}`
}

export function eventLabel(starts: Moment, ends: Moment, today: string): string {
  if (starts.time == null) return 'All day'
  const from = starts.date < today ? '' : clock(starts.time)
  const to = ends.date > today || ends.time == null ? '' : clock(ends.time)
  if (from === '' && to === '') return 'All day'
  if (from === '') return `Until ${to}`
  if (to === '') return `From ${from}`
  return from === to ? from : `${from} to ${to}`
}
