import type { Due } from '../api/schema'

const MINUTE_MS = 60_000
const DAY_MS = 86_400_000

function isKnown(zone: string): boolean {
  try {
    return new Intl.DateTimeFormat('sv-SE', { timeZone: zone }).resolvedOptions().timeZone !== ''
  } catch {
    return false
  }
}

function wallClock(instant: number, zone: string): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: zone, dateStyle: 'short', timeStyle: 'medium' }).format(instant)
}

function offset(instant: number, zone: string): number {
  return Date.parse(`${wallClock(instant, zone).replace(' ', 'T')}Z`) - instant
}

function instantOf(date: string, time: string, zone: string): number {
  const asUtc = Date.parse(`${date}T${time.slice(0, 5)}:00Z`)
  const [before, after] = [asUtc - DAY_MS, asUtc + DAY_MS].map((near) => asUtc - offset(near, zone))
  const isRight = (instant: number | undefined) => instant !== undefined && instant + offset(instant, zone) === asUtc
  return (!isRight(before) && isRight(after) ? after : before) ?? asUtc
}

export function remindedAt(due: Due, wholeDayTasksAt: string, minutesBefore: number): Due | undefined {
  if (!isKnown(due.zone)) return undefined
  const { date, time, zone } = due
  const instant = instantOf(date, time ?? wholeDayTasksAt, zone) - minutesBefore * MINUTE_MS
  const [day = date, clock = null] = wallClock(instant, zone).split(' ')
  return { date: day, time: clock, zone }
}
