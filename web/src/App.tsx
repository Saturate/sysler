import { useState } from 'react'
import type { Api } from './api/client'
import type { Household } from './device/household'
import type { Session } from './session/session'
import { Shell } from './screens/Shell'
import { SignedIn } from './screens/SignedIn'

interface Props {
  readonly api: Api
  readonly session: Session
  readonly household: Household | undefined
  readonly problem?: string | undefined
  readonly zone: string
  readonly clearDevice: () => Promise<void>
  readonly goTo: (address: URL) => void
}

export function App({ api, session, household: opened, problem: problemOnArrival, zone, clearDevice, goTo }: Props) {
  const [household, setHousehold] = useState(opened)
  const [problem, setProblem] = useState(problemOnArrival)
  const [isSigningOut, setIsSigningOut] = useState(false)
  const [unsentAtSignOut, setUnsentAtSignOut] = useState(0)

  async function signIn() {
    setProblem(undefined)
    try {
      goTo(await session.signInAddress())
    } catch {
      setProblem('The sign-in page could not be reached. Check your connection and try again.')
    }
  }

  async function signOut() {
    household?.stop()
    setHousehold(undefined)
    setUnsentAtSignOut(0)
    setIsSigningOut(true)
    try {
      const { serverTold } = await session.signOut(clearDevice)
      setProblem(serverTold ? undefined : 'You are signed out here, but the sign-in server could not be told.')
    } catch {
      setProblem('Some data could not be removed from this device. Clear this site’s data in the browser settings.')
    } finally {
      setIsSigningOut(false)
    }
  }

  function askToSignOut() {
    const unsent = household?.current().unsent ?? 0
    if (unsent > 0) setUnsentAtSignOut(unsent)
    else void signOut()
  }

  const trouble = problem !== undefined && (
    <div role="alert" className="notice">
      <p>{problem}</p>
    </div>
  )

  if (household === undefined) {
    return (
      <Shell route={undefined}>
        <div className="welcome">
          {trouble}
          {isSigningOut ? (
            <p role="status">Signing out</p>
          ) : (
            <>
              <h1>The household, in one place</h1>
              <button type="button" className="button main" onClick={() => void signIn()}>
                Sign in
              </button>
            </>
          )}
        </div>
      </Shell>
    )
  }

  return (
    <SignedIn
      api={api}
      household={household}
      zone={zone}
      notices={
        <>
          {trouble}
          {unsentAtSignOut > 0 && (
            <div role="alertdialog" aria-label="Changes not sent" className="notice">
              <p>{unsentAtSignOut} of your changes have not been sent. Signing out now loses them.</p>
              <button
                type="button"
                className="button"
                onClick={() => {
                  setUnsentAtSignOut(0)
                }}
              >
                Stay signed in
              </button>
              <button type="button" className="button" onClick={() => void signOut()}>
                Sign out and lose them
              </button>
            </div>
          )}
        </>
      }
      onSignIn={() => void signIn()}
      onSignOut={askToSignOut}
    />
  )
}
