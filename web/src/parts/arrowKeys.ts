import { KeyboardSensor } from '@dnd-kit/dom'
import { restingPlaceOf } from './restingPlace'

const EDGE_PX = 24

type Direction = Parameters<KeyboardSensor['handleMove']>[0]

interface Point {
  readonly x: number
  readonly y: number
}

function within(value: number, low: number, high: number): number {
  return Math.max(Math.min(value, high - EDGE_PX), low + EDGE_PX)
}

function inDocumentOrder(one: Element, other: Element): number {
  return one.compareDocumentPosition(other) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1
}

export class OnePlaceAtATime extends KeyboardSensor {
  protected override handleMove(direction: Direction, event: KeyboardEvent): void {
    event.preventDefault()
    const isSideways = direction === 'left' || direction === 'right'
    const kind = this.manager.dragOperation.source?.type
    const to =
      kind === 'step'
        ? this.#onNextStep(direction)
        : kind === 'column'
          ? this.#onNextColumn(direction)
          : isSideways
            ? this.#inNextPlace(direction)
            : this.#onNextCard(direction)
    if (to === undefined) return
    this.#measureWhatScrolled()
    this.manager.actions.move({ event, to })
    queueMicrotask(() => {
      this.#measureWhatScrolled()
      this.manager.collisionObserver.forceUpdate()
    })
  }

  #measureWhatScrolled(): void {
    for (const droppable of this.manager.registry.droppables) droppable.refreshShape()
  }

  #elements(kind: 'place' | 'card' | 'column' | 'step'): Element[] {
    return [...this.manager.registry.droppables]
      .filter(({ id, disabled }) => !disabled && String(id).startsWith(`${kind}:`))
      .flatMap(({ element }) => element ?? [])
      .toSorted(inDocumentOrder)
  }

  #placeUnder({ x, y }: Point): Element | undefined {
    return this.#elements('place').find((place) => {
      const { left, right, top, bottom } = place.getBoundingClientRect()
      return left <= x && x <= right && top <= y && y <= bottom
    })
  }

  #inNextPlace(direction: 'left' | 'right'): Point | undefined {
    const { current } = this.manager.dragOperation.position
    const places = this.#elements('place')
    const here = this.#placeUnder(current)
    const next = here && places[places.indexOf(here) + (direction === 'right' ? 1 : -1)]
    if (next === undefined) return undefined
    next.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    const { left, width, top, bottom } = next.getBoundingClientRect()
    return {
      x: left + width / 2,
      y: within(within(current.y, top, bottom), 0, innerHeight),
    }
  }

  #onNextColumn(direction: Direction): Point | undefined {
    if (direction === 'up' || direction === 'down') return undefined
    const { current } = this.manager.dragOperation.position
    const columns = this.#elements('column')
    const next =
      direction === 'right'
        ? columns.find((column) => restingPlaceOf(column).left > current.x)
        : columns.findLast((column) => restingPlaceOf(column).right < current.x)
    if (next === undefined) return undefined
    next.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    const { left, width } = restingPlaceOf(next)
    return { x: left + width / 2, y: current.y }
  }

  #onNextStep(direction: Direction): Point | undefined {
    if (direction === 'left' || direction === 'right') return undefined
    const { current } = this.manager.dragOperation.position
    const steps = this.#elements('step')
    const next =
      direction === 'down'
        ? steps.find((step) => restingPlaceOf(step).top > current.y)
        : steps.findLast((step) => restingPlaceOf(step).bottom < current.y)
    if (next === undefined) return undefined
    next.scrollIntoView({ block: 'nearest' })
    const { top, height } = restingPlaceOf(next)
    return { x: current.x, y: top + height / 2 }
  }

  #onNextCard(direction: 'up' | 'down'): Point | undefined {
    const { current } = this.manager.dragOperation.position
    const here = this.#placeUnder(current)
    if (here === undefined) return undefined
    const cards = this.#elements('card')
      .filter((card) => here.contains(card))
      .map(restingPlaceOf)
    const next =
      direction === 'down'
        ? cards.find(({ top }) => top > current.y)
        : cards.findLast(({ bottom }) => bottom < current.y)
    if (next !== undefined) return { x: next.left + next.width / 2, y: next.top + next.height / 2 }
    const last = cards.at(-1)
    return direction === 'down' && last !== undefined && current.y < last.bottom
      ? { x: current.x, y: last.bottom + EDGE_PX }
      : undefined
  }
}
