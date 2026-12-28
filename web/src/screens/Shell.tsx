import { type ReactNode, useEffect, useRef } from 'react'
import { useLook } from '../look/look'
import { addressOf, type Route } from './route'

const PLACES: readonly { readonly name: string; readonly route: Route }[] = [
  { name: 'Today', route: { screen: 'today' } },
  { name: 'Settings', route: { screen: 'settings' } },
]

function Links({ route }: { readonly route: Route }) {
  return PLACES.map(({ name, route: to }) => (
    <a key={name} href={addressOf(to)} aria-current={route.screen === to.screen ? 'page' : undefined}>
      {name}
    </a>
  ))
}

interface Props {
  readonly route: Route | undefined
  readonly children: ReactNode
}

export function Shell({ route, children }: Props) {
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
          <Links route={route} />
        </nav>
      )}
      <main ref={main} tabIndex={-1}>
        {children}
      </main>
      {route !== undefined && (
        <nav className="tabs" aria-label="Main">
          <Links route={route} />
        </nav>
      )}
    </div>
  )
}
