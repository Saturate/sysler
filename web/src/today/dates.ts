import type { Due, Moment } from '../api/schema'

const LOCALE = 'en-GB'

export function longDate(date: string): string {
  return new Intl.DateTimeFormat(LOCALE, { weekday: 'long', day: 'numeric', month: 'long', timeZone: 'UTC' }).format(
    new Date(`${date}T00:00:00Z`),
  )
}

function shortDate(date: string): string {
  return new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short', timeZone: 'UTC' }).format(
    new Date(`${date}T00:00:00Z`),
  )
}

export function clock(time: string): string {
  return time.slice(0, 5)
}

export function dueLabel(due: Due, today: string, zone: string): string {
  const parts = [
    ...(due.date === today ? [] : [shortDate(due.date)]),
    ...(due.time == null ? [] : [clock(due.time)]),
    ...(due.time == null || due.zone === zone ? [] : [`(${due.zone})`]),
  ]
  return parts.join(' ')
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
