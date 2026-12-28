import { Component, createRef, type ReactNode } from 'react'
import { isCalm } from './calm'
import { type Slide, slidesBetween, type Spot } from './slides'

const NAME = 'settling'
const TIMING = { id: NAME, duration: 220, easing: 'cubic-bezier(.2,.8,.3,1)' }
const LANDS_BY_ITSELF = '[data-lands]'

type Spots = ReadonlyMap<string, Spot>

function nameOf(element: Element | null | undefined): string | undefined {
  return element?.getAttribute('data-slides') ?? undefined
}

function slidersIn(root: Element): ReadonlyMap<string, HTMLElement> {
  const found = [...root.querySelectorAll<HTMLElement>('[data-slides]')]
  return new Map(
    found.flatMap((element) => {
      const name = nameOf(element)
      return name === undefined || element.closest('[data-dnd-placeholder]') !== null ? [] : [[name, element] as const]
    }),
  )
}

function spotOf(element: HTMLElement): Spot {
  const { x, y } = element.getBoundingClientRect()
  return {
    x,
    y,
    inside: nameOf(element.parentElement?.closest('[data-slides]')),
    isHeld: element.closest('[data-dnd-dragging]') !== null,
  }
}

function spotsOf(sliders: ReadonlyMap<string, HTMLElement>): Spots {
  return new Map([...sliders].map(([name, element]) => [name, spotOf(element)]))
}

function play(element: HTMLElement, slide: Slide): void {
  const from =
    slide === 'appears'
      ? { opacity: 0, transform: 'scale(.97)' }
      : { transform: `translate(${slide.x}px, ${slide.y}px)`, zIndex: 1 }
  const to = slide === 'appears' ? { opacity: 1, transform: 'none' } : { transform: 'none', zIndex: 1 }
  element.animate([from, to], TIMING)
}

interface Props {
  readonly className: string
  readonly children: ReactNode
}

export class Settling extends Component<Props> {
  readonly #root = createRef<HTMLDivElement>()

  override getSnapshotBeforeUpdate(): Spots {
    const root = this.#root.current
    return root === null || isCalm() ? new Map() : spotsOf(slidersIn(root))
  }

  override componentDidUpdate(_props: Props, _state: unknown, before: Spots): void {
    const root = this.#root.current
    if (root === null || before.size === 0) return
    const sliders = slidersIn(root)
    for (const element of sliders.values()) {
      for (const running of element.getAnimations()) if (running.id === NAME) running.cancel()
    }
    for (const [name, slide] of slidesBetween(before, spotsOf(sliders))) {
      const element = sliders.get(name)
      if (element === undefined || (before.get(name)?.isHeld === true && element.matches(LANDS_BY_ITSELF))) continue
      play(element, slide)
    }
  }

  override render(): ReactNode {
    return (
      <div ref={this.#root} className={this.props.className}>
        {this.props.children}
      </div>
    )
  }
}
