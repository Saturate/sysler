import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type ReactNode, useEffect, useRef } from 'react'
import type { Project } from '../api/schema'
import { dotColour } from '../look/colours'
import { useLook } from '../look/look'
import { Drawn } from '../parts/Drawn'
import { withVariables } from '../parts/style'
import { addressOf, pageOf, type Route } from './route'

interface Place {
  readonly name: string
  readonly route: Route
}

const BOARDS: Route = { screen: 'board', project: undefined }

function placesIn() {
  return {
    today: { name: t`Today`, route: { screen: 'today' } },
    week: { name: t`Week`, route: { screen: 'week', day: undefined } },
    month: { name: t`Month`, route: { screen: 'month', day: undefined } },
    search: { name: t`Search`, route: { screen: 'search' } },
    settings: { name: t`Settings`, route: { screen: 'settings' } },
  } as const satisfies Record<string, Place>
}

function Link({ place, at, children }: { readonly place: Place; readonly at: Route; readonly children?: ReactNode }) {
  const isHere = pageOf(place.route) === pageOf(at)
  return (
    <a href={addressOf(place.route)} aria-current={isHere ? 'page' : undefined}>
      {children}
      <Drawn text={place.name} />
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
  const { today, week, month, search, settings } = placesIn()
  const main = useRef<HTMLElement>(null)
  const page = route === undefined ? undefined : pageOf(route)
  const lastPage = useRef(page)
  useEffect(() => {
    if (lastPage.current === page) return
    lastPage.current = page
    main.current?.focus({ preventScroll: true })
    document.querySelectorAll('.app, .list, .view').forEach((scroller) => {
      scroller.scrollTo(0, 0)
    })
  }, [page])
  return (
    <div className={route === undefined ? 'app signed-out' : 'app'} data-theme={theme} data-mode={shown}>
      {route !== undefined && (
        <nav className="side" aria-label={t`Main`}>
          <span className="brand">Sysler</span>
          {[today, week, month, search].map((place) => (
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
          <Link place={{ name: t`New project`, route: { screen: 'new-project' } }} at={route} />
          <div className="gap" />
          <Link place={settings} at={route} />
        </nav>
      )}
      <main ref={main} tabIndex={-1}>
        {children}
      </main>
      {route !== undefined && (
        <nav className="tabs" aria-label={t`Main`}>
          {[today, route.screen === 'month' ? { ...month, name: week.name } : week, search].map((place) => (
            <Link key={place.name} place={place} at={route} />
          ))}
          <a href={addressOf(BOARDS)} aria-current={route.screen === 'board' ? 'page' : undefined}>
            <Trans>Boards</Trans>
          </a>
          <Link place={settings} at={route} />
        </nav>
      )}
    </div>
  )
}
