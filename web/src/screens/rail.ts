import type { Event } from '../api/schema'

export interface Placed {
  readonly event: Event
  readonly from: number
  readonly to: number
  readonly lane: number
  readonly lanes: number
}

const USUAL_START = 7
const SHORTEST_HOURS = 0.5

export function hourOf(time: string): number {
  const [hours = 0, minutes = 0] = time.split(':').map(Number)
  return hours + minutes / 60
}

export function isAllDay({ starts, ends }: Event, day: string): boolean {
  return starts.time == null || (starts.date < day && ends.date > day)
}

export function placeOnRail(events: readonly Event[], day: string): { start: number; placed: readonly Placed[] } {
  const timed = events
    .filter((event) => !isAllDay(event, day))
    .map((event) => {
      const from = event.starts.date < day ? 0 : hourOf(event.starts.time ?? '0')
      const to = event.ends.date > day ? 24 : hourOf(event.ends.time ?? '24')
      return { event, from, to: Math.min(24, Math.max(to, from + SHORTEST_HOURS)) }
    })
    .sort((one, other) => one.from - other.from || other.to - one.to)

  const placed: Placed[] = []
  let together: { event: Event; from: number; to: number; lane: number }[] = []
  const settle = () => {
    const lanes = Math.max(0, ...together.map(({ lane }) => lane + 1))
    placed.push(...together.map((one) => ({ ...one, lanes })))
    together = []
  }
  for (const one of timed) {
    if (together.every(({ to }) => to <= one.from)) settle()
    const taken = new Set(together.filter(({ to }) => to > one.from).map(({ lane }) => lane))
    let lane = 0
    while (taken.has(lane)) lane += 1
    together.push({ ...one, lane })
  }
  settle()
  return { start: Math.min(USUAL_START, ...timed.map(({ from }) => Math.floor(from))), placed }
}
