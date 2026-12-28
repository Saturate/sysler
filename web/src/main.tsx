import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { connect } from './api/client'
import { App, type Arrival } from './App'
import { clearDevice } from './session/clearDevice'
import { openSession } from './session/session'
import { deviceTokens } from './session/tokenStore'
import './style.css'

const CALLBACK = '/callback'

const session = openSession(
  { issuer: new URL(__ISSUER__), clientId: __CLIENT_ID__, redirectUri: new URL(CALLBACK, location.origin).href },
  deviceTokens,
)

async function arrive(): Promise<Arrival> {
  if (location.pathname !== CALLBACK) return { signedIn: await session.isSignedIn() }
  const returnedTo = new URL(location.href)
  history.replaceState(null, '', '/')
  try {
    await session.finishSignIn(returnedTo)
    return { signedIn: true }
  } catch {
    return { signedIn: await session.isSignedIn(), problem: 'The sign-in did not finish. Try again.' }
  }
}

const root = document.getElementById('root')
if (root === null) throw new Error('index.html has no root element')

createRoot(root).render(
  <StrictMode>
    <App
      api={connect(session, location.origin)}
      session={session}
      arrival={await arrive()}
      zone={Intl.DateTimeFormat().resolvedOptions().timeZone}
      clearDevice={clearDevice}
      goTo={(address) => {
        location.assign(address)
      }}
    />
  </StrictMode>,
)
