import { type ReactNode, useEffect } from 'react'
import { Settling } from '../parts/Settling'

interface Props {
  readonly name: 'today' | 'week' | 'month' | 'boards' | 'settings' | 'single'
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
      <div className={aside == null || aside === false ? `view ${name} alone` : `view ${name}`}>
        <Settling className="list">
          {notices}
          {children}
        </Settling>
        {aside}
      </div>
      <div className="plant" />
    </>
  )
}
