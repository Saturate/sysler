export interface Spot {
  readonly place: string
  readonly before?: string
}

export interface Row {
  readonly place: string
  readonly items: readonly string[]
}

export type Order = readonly Row[]
type Shift = 1 | -1

export function shiftsFor(order: Order, moving: string, { place, before }: Spot): ReadonlyMap<string, Shift> {
  const from = order.find(({ items }) => items.includes(moving))
  const to = order.find((row) => row.place === place)
  if (from === undefined || to === undefined || before === moving) return new Map()
  const start = from.items.indexOf(moving)
  const end = before === undefined ? to.items.length : to.items.indexOf(before)
  const shifted = (items: readonly string[], shift: Shift) => items.map((id) => [id, shift] as const)
  if (from !== to) return new Map([...shifted(from.items.slice(start + 1), -1), ...shifted(to.items.slice(end), 1)])
  return new Map(end > start ? shifted(from.items.slice(start + 1, end + 1), -1) : shifted(from.items.slice(end, start), 1))
}

export function isSameOrder(one: Order, other: Order): boolean {
  const text = (order: Order) => order.map(({ place, items }) => [place, ...items].join(' ')).join('\n')
  return text(one) === text(other)
}
