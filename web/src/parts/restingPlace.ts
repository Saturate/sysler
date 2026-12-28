import type { DroppableInput } from '@dnd-kit/dom'

type CollisionDetector = NonNullable<DroppableInput['collisionDetector']>

const UNDER_THE_POINTER = { priority: 3, type: 2 } as const
const OVERLAPPING = { priority: 2, type: 1 } as const

export function restingPlaceOf(element: Element): DOMRect {
  const { x, y, width, height } = element.getBoundingClientRect()
  const { translate } = getComputedStyle(element)
  const [shiftX = 0, shiftY = 0] = translate === 'none' ? [] : translate.split(' ').map(parseFloat)
  return new DOMRect(x - shiftX, y - shiftY, width, height)
}

export const overItsRestingPlace: CollisionDetector = ({ droppable, dragOperation }) => {
  const element: unknown = Reflect.get(droppable, 'element')
  const held = dragOperation.shape?.current.boundingRectangle
  if (!(element instanceof Element) || held === undefined) return null
  const { left, right, top, bottom, width, height } = restingPlaceOf(element)
  const { x, y } = dragOperation.position.current
  if (left <= x && x <= right && top <= y && y <= bottom) {
    const away = Math.hypot(x - (left + right) / 2, y - (top + bottom) / 2)
    return { id: droppable.id, value: 1 / Math.max(away, 1), ...UNDER_THE_POINTER }
  }
  const sharedWidth = Math.min(right, held.right) - Math.max(left, held.left)
  const sharedHeight = Math.min(bottom, held.bottom) - Math.max(top, held.top)
  if (sharedWidth <= 0 || sharedHeight <= 0) return null
  return { id: droppable.id, value: (sharedWidth * sharedHeight) / (width * height), ...OVERLAPPING }
}
