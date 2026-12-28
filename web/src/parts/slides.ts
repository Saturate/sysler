export interface Spot {
  readonly x: number
  readonly y: number
  readonly inside: string | undefined
  readonly isHeld: boolean
}

interface Offset {
  readonly x: number
  readonly y: number
}

export type Slide = Offset | 'appears'
type Spots = ReadonlyMap<string, Spot>

const LEAST_PX = 1
const NOWHERE: Offset = { x: 0, y: 0 }

function isMoved({ x, y }: Offset): boolean {
  return Math.abs(x) >= LEAST_PX || Math.abs(y) >= LEAST_PX
}

function offsetOf(key: string, before: Spots, after: Spots): Offset | undefined {
  const [was, is] = [before.get(key), after.get(key)]
  return was && is && { x: was.x - is.x, y: was.y - is.y }
}

function isMovedTogether(before: Spots, after: Spots): boolean {
  if (before.size !== after.size) return false
  const [first, ...others] = [...after.keys()].map((key) => offsetOf(key, before, after))
  return others.every((one) => one && first && !isMoved({ x: one.x - first.x, y: one.y - first.y }))
}

export function slidesBetween(before: Spots, after: Spots): ReadonlyMap<string, Slide> {
  const slides = new Map<string, Slide>()
  const isAllNew = [...after.keys()].every((key) => !before.has(key))
  if (isAllNew || isMovedTogether(before, after)) return slides
  for (const [key, { inside, isHeld }] of after) {
    const own = offsetOf(key, before, after)
    if (isHeld) continue
    if (own === undefined) {
      if (inside === undefined || before.has(inside)) slides.set(key, 'appears')
      continue
    }
    const stayedInside = inside !== undefined && before.get(key)?.inside === inside
    const along = (stayedInside ? offsetOf(inside, before, after) : undefined) ?? NOWHERE
    const slide = { x: own.x - along.x, y: own.y - along.y }
    if (isMoved(slide)) slides.set(key, slide)
  }
  return slides
}
