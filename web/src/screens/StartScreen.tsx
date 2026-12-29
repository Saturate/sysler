import type { ReactNode } from 'react'
import { Slice } from '../parts/Slice'

interface Props {
  readonly notices: ReactNode
  readonly isSigningOut: boolean
  readonly onSignIn: () => void
}

export function StartScreen({ notices, isSigningOut, onSignIn }: Props) {
  return (
    <div className="welcome">
      <div className="greeting">
        {notices}
        <h1>Sysler</h1>
        <p>What needs doing, when, and who is on it.</p>
        {isSigningOut ? (
          <p role="status">Signing out</p>
        ) : (
          <button type="button" className="button main" onClick={onSignIn}>
            Sign in
          </button>
        )}
      </div>
      <div className="picture">
        <div className="plant" />
        <Slice />
      </div>
    </div>
  )
}
