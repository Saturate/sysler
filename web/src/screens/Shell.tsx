import { type ReactNode, useEffect, useRef } from 'react'
import type { Project } from '../api/schema'
import { dotColour } from '../look/colours'
import { useLook } from '../look/look'
import { withVariables } from '../parts/style'
import { addressOf, type Route } from './route'

interface Place {
  readonly name: string
  readonly route: Route
}

const FIRST: readonly Place[] = [
  { name: 'Today', route: { screen: 'today' } },
  { name: 'Week', route: { screen: 'week' } },
  { name: 'Search', route: { screen: 'search' } },
]
const BOARDS: Route = { screen: 'board', project: undefined }
const LAST: Place = { name: 'Settings', route: { screen: 'settings' } }

function Link({ place, at, children }: { readonly place: Place; readonly at: Route; readonly children?: ReactNode }) {
  const isHere = addressOf(place.route) === addressOf(at)
  return (
    <a href={addressOf(place.route)} aria-current={isHere ? 'page' : undefined}>
      {children}
      {place.name}
    </a>
  )
}

interface Props {
  readonly route: Route | undefined
  readonly projects: readonly Project[]
  readonly children: ReactNode
}

export function Shell({ route, projects, children }: Props) {
  const { theme, shown } = useLook()
  const main = useRef<HTMLElement>(null)
  const address = route === undefined ? undefined : addressOf(route)
  const lastAddress = useRef(address)
  useEffect(() => {
    if (lastAddress.current === address) return
    lastAddress.current = address
    main.current?.focus({ preventScroll: true })
    document.querySelectorAll('.app, .list, .view').forEach((scroller) => {
      scroller.scrollTo(0, 0)
    })
  }, [address])
  return (
    <div className={route === undefined ? 'app signed-out' : 'app'} data-theme={theme} data-mode={shown}>
      {route !== undefined && (
        <nav className="side" aria-label="Main">
          <span className="brand">Sysler</span>
          {FIRST.map((place) => (
            <Link key={place.name} place={place} at={route} />
          ))}
          <div className="gap" />
          {projects
            .filter(({ archived }) => !archived)
            .map(({ id, name }) => (
              <Link key={id} place={{ name, route: { screen: 'board', project: id } }} at={route}>
                <i className="dot" style={withVariables({ '--d': dotColour(id) })} />
              </Link>
            ))}
          <Link place={{ name: 'New project', route: { screen: 'new-project' } }} at={route} />
          <div className="gap" />
          <Link place={LAST} at={route} />
        </nav>
      )}
      <main ref={main} tabIndex={-1}>
        {children}
      </main>
      {route !== undefined && (
        <nav className="tabs" aria-label="Main">
          {FIRST.map((place) => (
            <Link key={place.name} place={place} at={route} />
          ))}
          <a href={addressOf(BOARDS)} aria-current={route.screen === 'board' ? 'page' : undefined}>
            Boards
          </a>
          <Link place={LAST} at={route} />
        </nav>
      )}
    </div>
  )
}
