import { t } from '@lingui/core/macro'
import { Accessibility, PointerActivationConstraints, PointerSensor } from '@dnd-kit/dom'
import { DragDropProvider, useDraggable, useDragOperation, useDroppable } from '@dnd-kit/react'
import { createContext, type CSSProperties, type ReactNode, type Ref, useContext, useMemo, useState } from 'react'
import { flushSync } from 'react-dom'
import { OnePlaceAtATime } from './arrowKeys'
import { isSameOrder, type Order, shiftsFor, type Spot } from './makingRoom'
import { overItsRestingPlace } from './restingPlace'
import { withVariables } from './style'

const BEHIND_ITS_CARDS = 1
const MOUSE_PX = 5
const TOUCH_MS = 250
const TOUCH_TOLERANCE_PX = 8
const CONTROLS = 'button:not([data-handle]), input, select, textarea'

type Kind = 'card' | 'column' | 'step'

const sensors = [
  PointerSensor.configure({
    activatorElements: (source) =>
      source.type === 'column' ? [source.handle?.closest('h2') ?? undefined] : [source.element, source.handle],
    preventActivation: ({ target }) => target instanceof Element && target.closest(CONTROLS) !== null,
    activationConstraints: ({ pointerType }, { type }) =>
      pointerType === 'touch' && type !== 'step'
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
  if (isBelowSource(source, target)) return name === undefined ? t`the place after this task` : t`the place after ${name}`
  return name === undefined ? t`the place before this task` : t`the place before ${name}`
}

type Spoken = NonNullable<ConstructorParameters<typeof Accessibility>[1]>

const announcements: NonNullable<Spoken['announcements']> = {
  dragstart: ({ operation: { source } }) => {
    const name = textIn(source?.data, 'name') ?? t`the task`
    return t`Picked up ${name}.`
  },
  dragover: ({ operation: { source, target, transform } }) => {
    if (transform.x === 0 && transform.y === 0) return undefined
    const place = spotName(source?.data, target?.data) ?? t`nothing`
    return t`Over ${place}.`
  },
  dragend: ({ operation: { source, target }, canceled }) => {
    if (canceled || target === null) return t`Not moved.`
    const place = spotName(source?.data, target.data) ?? t`the page`
    return t`Dropped on ${place}.`
  },
}

function spoken(): Spoken {
  const draggable = t`Press space to pick it up, move it with the arrow keys, press space to drop it, or escape to cancel.`
  return { screenReaderInstructions: { draggable }, announcements }
}

interface Size {
  readonly width: number
  readonly height: number
}

interface Room {
  readonly shifts: ReturnType<typeof shiftsFor>
  readonly isMoving: boolean
  readonly size: Size
}

const NO_SIZE: Size = { width: 0, height: 0 }
const NO_SHIFTS: Room['shifts'] = new Map()
const MakingRoom = createContext<Room>({ shifts: NO_SHIFTS, isMoving: false, size: NO_SIZE })

type LetGo = { readonly in: Order } | 'put back'

function spotOf(target: Data): Spot | undefined {
  const [place, before] = [textIn(target, 'place'), textIn(target, 'before')]
  if (place === undefined) return undefined
  return before === undefined ? { place } : { place, before }
}

interface ProviderProps {
  readonly order?: Order
  readonly onDrop: (id: string, spot: Spot) => Promise<void>
  readonly children: ReactNode
}

const UNORDERED: Order = []

export function Dragging({ order = UNORDERED, onDrop, children }: ProviderProps) {
  const [size, setSize] = useState(NO_SIZE)
  const [letGo, setLetGo] = useState<LetGo>()
  const letGoBeforeTheOrderChanges = (how: LetGo) => {
    flushSync(() => {
      setLetGo(how)
    })
  }
  return (
    <DragDropProvider
      sensors={sensors}
      plugins={(defaults) => [...defaults, Accessibility.configure(spoken())]}
      onDragStart={({ operation: { source } }) => {
        setLetGo(undefined)
        const { width, height } = source?.element?.getBoundingClientRect() ?? NO_SIZE
        setSize({ width, height })
      }}
      onDragEnd={(event) => {
        const { source, target } = event.operation
        const spot = spotOf(target?.data)
        if (event.canceled || source === null || spot === undefined || spot.before === String(source.id)) {
          letGoBeforeTheOrderChanges('put back')
          return
        }
        letGoBeforeTheOrderChanges({ in: order })
        const held = event.suspend()
        void onDrop(String(source.id), spot).finally(() => {
          held.resume()
        })
      }}
    >
      <RoomFor order={order} size={size} letGo={letGo}>
        {children}
      </RoomFor>
    </DragDropProvider>
  )
}

interface RoomProps {
  readonly order: Order
  readonly size: Size
  readonly letGo: LetGo | undefined
  readonly children: ReactNode
}

function RoomFor({ order, size, letGo, children }: RoomProps) {
  const { source, target } = useDragOperation()
  const [moving, spot] = [source?.id, spotOf(target?.data)]
  const [place, before] = [spot?.place, spot?.before]
  const room = useMemo((): Room => {
    const hasLanded = typeof letGo === 'object' && !isSameOrder(letGo.in, order)
    if (moving === undefined || hasLanded) return { shifts: NO_SHIFTS, isMoving: false, size }
    const isOnItsWay = place !== undefined && letGo !== 'put back'
    const to = isOnItsWay && (before === undefined ? { place } : { place, before })
    return { shifts: to ? shiftsFor(order, String(moving), to) : NO_SHIFTS, isMoving: true, size }
  }, [order, size, letGo, moving, place, before])
  return <MakingRoom value={room}>{children}</MakingRoom>
}

interface PlaceProps {
  readonly place: string
  readonly name: string
  readonly className: string
  readonly sectionRef?: (element: HTMLElement | null) => void
  readonly style?: CSSProperties
  readonly slides?: string
  readonly lands?: boolean
  readonly children: ReactNode
}

export function DropPlace({ place, name, className, sectionRef, style, slides, lands, children }: PlaceProps) {
  const { ref, isDropTarget } = useDroppable({
    id: `place:${place}`,
    data: { place, name },
    accept: 'card',
    collisionPriority: BEHIND_ITS_CARDS,
  })
  return (
    <section
      ref={(element) => {
        ref(element)
        sectionRef?.(element)
      }}
      aria-label={name}
      className={isDropTarget ? `${className} over` : className}
      style={style}
      data-slides={slides}
      data-lands={lands === true ? '' : undefined}
    >
      {children}
    </section>
  )
}

interface Options {
  readonly kind: Kind
  readonly id: string
  readonly name: string
  readonly place: string
  readonly index: number | undefined
}

export function useMovable({ kind, id, name, place, index }: Options) {
  const data = { name, place, index, before: id }
  const { source } = useDragOperation()
  const { shifts, isMoving, size } = useContext(MakingRoom)
  const { ref: dragRef, handleRef } = useDraggable({ id, type: kind, data })
  const { ref: dropRef, isDropTarget } = useDroppable({
    id: `${kind}:${id}`,
    data,
    accept: kind,
    disabled: index === undefined,
    collisionDetector: overItsRestingPlace,
  })
  const isOverAnother = isDropTarget && source?.id !== id
  const dropSide = isOverAnother ? (isBelowSource(source?.data, data) ? 'after' : 'before') : ''
  const shift = shifts.get(id) ?? 0
  return {
    handleRef,
    className: `movable ${isMoving ? 'shifting' : ''} ${dropSide}`,
    style: withVariables(shift === 0 ? {} : { '--shift': shift, '--w': `${size.width}px`, '--h': `${size.height}px` }),
    ref: (element: HTMLElement | null) => {
      dragRef(element)
      dropRef(element)
    },
  }
}

interface HandleProps {
  readonly handleRef: Ref<HTMLButtonElement>
  readonly label: string
  readonly className?: string
}

export function Handle({ handleRef, label, className = 'handle' }: HandleProps) {
  return (
    <button type="button" ref={handleRef} className={className} data-handle aria-label={label}>
      <svg viewBox="0 0 10 16" aria-hidden="true">
        {[3, 8, 13].flatMap((y) => [2.5, 7.5].map((x) => <circle key={`${x} ${y}`} cx={x} cy={y} r="1.3" />))}
      </svg>
    </button>
  )
}
