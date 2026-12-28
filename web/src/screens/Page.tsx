import { type ReactNode, useEffect } from 'react'

interface Props {
  readonly name: 'today' | 'week' | 'boards' | 'settings' | 'single'
  readonly title: string
  readonly notices: ReactNode
  readonly aside?: ReactNode
  readonly children: ReactNode
}

export function Page({ name, title, notices, aside, children }: Props) {
  useEffect(() => {
    document.title = `${title}, Sysler`
  }, [title])
  return (
    <>
      <div className={aside == null ? `view ${name} alone` : `view ${name}`}>
        <div className="list">
          {notices}
          {children}
        </div>
        {aside}
      </div>
      <div className="plant" />
    </>
  )
}
