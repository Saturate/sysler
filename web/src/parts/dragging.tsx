import { Accessibility, PointerActivationConstraints, PointerSensor } from '@dnd-kit/dom'
import { DragDropProvider, useDraggable, useDragOperation, useDroppable } from '@dnd-kit/react'
import type { ReactNode } from 'react'
import { OnePlaceAtATime } from './arrowKeys'

const BEHIND_ITS_CARDS = 1
const MOUSE_PX = 5
const TOUCH_MS = 250
const TOUCH_TOLERANCE_PX = 8
const CONTROLS = 'button:not([data-handle]), input, select, textarea'

export interface Spot {
  readonly place: string
  readonly before?: string
}

const sensors = [
  PointerSensor.configure({
    activatorElements: (source) => [source.element, source.handle],
    preventActivation: ({ target }) => target instanceof Element && target.closest(CONTROLS) !== null,
    activationConstraints: ({ pointerType }) =>
      pointerType === 'touch'
        ? [new PointerActivationConstraints.Delay({ value: TOUCH_MS, tolerance: TOUCH_TOLERANCE_PX })]
        : [new PointerActivationConstraints.Distance({ value: MOUSE_PX })],
  }),
  OnePlaceAtATime,
]

function textIn(data: object | undefined, key: string): string | undefined {
  const value: unknown = data === undefined ? undefined : Reflect.get(data, key)
  return typeof value === 'string' ? value : undefined
}

function numberIn(data: object | undefined, key: string): number | undefined {
  const value: unknown = data === undefined ? undefined : Reflect.get(data, key)
  return typeof value === 'number' ? value : undefined
}

type Data = object | undefined

function isBelowSource(source: Data, target: Data): boolean {
  const [from, to] = [source, target].map((data) => ({ place: textIn(data, 'place'), index: numberIn(data, 'index') }))
  if (from?.index === undefined || to?.index === undefined) return false
  return from.place === to.place && from.index < to.index
}

function spotName(source: Data, target: Data): string | undefined {
  const name = textIn(target, 'name')
  if (textIn(target, 'before') === undefined) return name
  return `the place ${isBelowSource(source, target) ? 'after' : 'before'} ${name ?? 'this task'}`
}

const spoken: NonNullable<ConstructorParameters<typeof Accessibility>[1]> = {
  screenReaderInstructions: {
    draggable: 'Press space to pick it up, move it with the arrow keys, press space to drop it, or escape to cancel.',
  },
  announcements: {
    dragstart: ({ operation: { source } }) => `Picked up ${textIn(source?.data, 'name') ?? 'the task'}.`,
    dragover: ({ operation: { source, target, transform } }) =>
      transform.x === 0 && transform.y === 0
        ? undefined
        : `Over ${spotName(source?.data, target?.data) ?? 'nothing'}.`,
    dragend: ({ operation: { source, target }, canceled }) =>
      canceled || target === null ? 'Not moved.' : `Dropped on ${spotName(source?.data, target.data) ?? 'the page'}.`,
  },
}

interface ProviderProps {
  readonly onDrop: (task: string, spot: Spot) => void
  readonly children: ReactNode
}

export function Dragging({ onDrop, children }: ProviderProps) {
  return (
    <DragDropProvider
      sensors={sensors}
      plugins={(defaults) => [...defaults, Accessibility.configure(spoken)]}
      onDragEnd={({ operation: { source, target }, canceled }) => {
        const place = textIn(target?.data, 'place')
        if (canceled || source === null || place === undefined) return
        const before = textIn(target?.data, 'before')
        if (before === String(source.id)) return
        onDrop(String(source.id), before === undefined ? { place } : { place, before })
      }}
    >
      {children}
    </DragDropProvider>
  )
}

interface PlaceProps {
  readonly place: string
  readonly name: string
  readonly className: string
  readonly children: ReactNode
}

export function DropPlace({ place, name, className, children }: PlaceProps) {
  const { ref, isDropTarget } = useDroppable({
    id: `place:${place}`,
    data: { place, name },
    collisionPriority: BEHIND_ITS_CARDS,
  })
  return (
    <section ref={ref} aria-label={name} className={isDropTarget ? `${className} over` : className}>
      {children}
    </section>
  )
}

interface CardOptions {
  readonly id: string
  readonly name: string
  readonly place: string
  readonly index: number | undefined
}

export function useCard({ id, name, place, index }: CardOptions) {
  const data = { name, place, index, before: id }
  const { source } = useDragOperation()
  const { ref: dragRef, handleRef } = useDraggable({ id, data })
  const { ref: dropRef, isDropTarget } = useDroppable({ id: `card:${id}`, data, disabled: index === undefined })
  const isOverAnother = isDropTarget && source?.id !== id
  return {
    handleRef,
    dropSide: isOverAnother ? (isBelowSource(source?.data, data) ? 'after' : 'before') : undefined,
    ref: (element: HTMLElement | null) => {
      dragRef(element)
      dropRef(element)
    },
  }
}
