import { plural, t } from '@lingui/core/macro'
import type { Due, Event, Moment } from '../api/schema'
import { dateLocale } from '../look/language'

export function written(date: string, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(dateLocale(), { ...options, timeZone: 'UTC' }).format(new Date(`${date}T00:00:00Z`))
}

export function longDate(date: string): string {
  return written(date, { weekday: 'long', day: 'numeric', month: 'long' })
}

export function shortDate(date: string): string {
  return written(date, { day: 'numeric', month: 'short' })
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
  return plural(days, { one: '# day late', other: '# days late' })
}

export function weekdayAndDate(date: string): { readonly weekday: string; readonly date: string } {
  return { weekday: written(date, { weekday: 'long' }), date: written(date, { day: 'numeric', month: 'long' }) }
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
  const near = [t`today`, t`tomorrow`][days]
  const year = due.date.slice(0, 4) === today.slice(0, 4) ? '' : ` ${due.date.slice(0, 4)}`
  const day = near ?? longDate(due.date) + year
  if (due.time == null) return day
  const time = clock(due.time)
  const elsewhere = due.zone === zone ? '' : ` (${due.zone})`
  return t`${day} at ${time}` + elsewhere
}

const HALF_A_YEAR = 180

export function briefDue(due: Due, today: string, zone: string): string {
  const near = [t`today`, t`tomorrow`][daysBetween(today, due.date)]
  const isThisYear = due.date.slice(0, 4) === today.slice(0, 4) || Math.abs(daysBetween(today, due.date)) < HALF_A_YEAR
  const day =
    near ?? written(due.date, { weekday: 'short', day: 'numeric', month: 'short', ...(isThisYear ? {} : { year: 'numeric' }) })
  return [day, ...(due.time == null ? [] : [clock(due.time)]), ...(due.time == null || due.zone === zone ? [] : [`(${due.zone})`])].join(' ')
}

function timesOn(day: string, starts: Moment, ends: Moment): { readonly from?: string; readonly to?: string } {
  if (starts.time == null) return {}
  return {
    ...(starts.date < day ? {} : { from: clock(starts.time) }),
    ...(ends.date > day || ends.time == null ? {} : { to: clock(ends.time) }),
  }
}

export function eventStart({ starts, ends }: Event, day: string): string | undefined {
  const { from, to } = timesOn(day, starts, ends)
  if (from !== undefined) return to === undefined ? t`From ${from}` : from
  return to === undefined ? undefined : t`Until ${to}`
}

export function eventLabel(event: Event, day: string): string {
  const { from, to } = timesOn(day, event.starts, event.ends)
  if (from !== undefined && to !== undefined && from !== to) return t`${from} to ${to}`
  return eventStart(event, day) ?? t`All day`
}
