import { Trans } from '@lingui/react/macro'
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
        <p><Trans>What needs doing, when, and who is on it.</Trans></p>
        {isSigningOut ? (
          <p role="status"><Trans>Signing out</Trans></p>
        ) : (
          <button type="button" className="button main" onClick={onSignIn}>
            <Trans>Sign in</Trans>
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
