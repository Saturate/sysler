import { useState } from 'react'
import type { Api } from './api/client'
import type { Session } from './session/session'
import { TodayScreen } from './today/TodayScreen'

export interface Arrival {
  readonly signedIn: boolean
  readonly problem?: string
}

interface Props {
  readonly api: Api
  readonly session: Session
  readonly arrival: Arrival
  readonly zone: string
  readonly clearDevice: () => Promise<void>
  readonly goTo: (address: URL) => void
}

export function App({ api, session, arrival, zone, clearDevice, goTo }: Props) {
  const [signedIn, setSignedIn] = useState(arrival.signedIn)
  const [problem, setProblem] = useState(arrival.problem)

  async function signIn() {
    setProblem(undefined)
    try {
      goTo(await session.signInAddress())
    } catch {
      setProblem('The sign-in page could not be reached. Check your connection and try again.')
    }
  }

  async function signOut() {
    try {
      const { serverTold } = await session.signOut(clearDevice)
      setSignedIn(false)
      setProblem(serverTold ? undefined : 'You are signed out here, but the sign-in server could not be told.')
    } catch {
      setProblem('Some data could not be removed from this device. Close other Sysler tabs and sign out again.')
    }
  }

  return (
    <>
      <header>
        <strong>Sysler</strong>
        {signedIn && (
          <button type="button" onClick={() => void signOut()}>
            Sign out
          </button>
        )}
      </header>
      <main>
        {problem !== undefined && <p role="alert">{problem}</p>}
        {signedIn ? (
          <TodayScreen api={api} zone={zone} onSignInAgain={() => void signIn()} />
        ) : (
          <>
            <h1>The household, in one place</h1>
            <button type="button" onClick={() => void signIn()}>
              Sign in
            </button>
          </>
        )}
      </main>
    </>
  )
}
