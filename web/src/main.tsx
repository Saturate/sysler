import { t } from '@lingui/core/macro'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { connect } from './api/client'
import { App } from './App'
import { Device } from './device/device'
import { Household } from './device/household'
import { pushBrowser } from './device/pushBrowser'
import { ReminderChannels } from './device/reminderChannels'
import { personalLanguage, showLanguage } from './look/language'
import { personalTheme } from './look/look'
import { loadRules } from './rules/rules'
import { go } from './screens/route'
import { clearDevice } from './session/clearDevice'
import { openSession } from './session/session'
import { deviceTokens } from './session/tokenStore'
import './look/shared.css'
import './look/freesia.css'
import './look/clementine.css'

const CALLBACK = '/callback'

const session = openSession(
  { issuer: new URL(__ISSUER__), clientId: __CLIENT_ID__, redirectUri: new URL(CALLBACK, location.origin).href },
  deviceTokens,
)

const api = connect(session, location.origin)

interface Arrival {
  readonly signedIn: boolean
  readonly justNow: boolean
  readonly problem?: string
}

async function arrive(): Promise<Arrival> {
  if (location.pathname !== CALLBACK) return { signedIn: await session.isSignedIn(), justNow: false }
  const returnedTo = new URL(location.href)
  history.replaceState(null, '', '/')
  try {
    await session.finishSignIn(returnedTo)
    return { signedIn: true, justNow: true }
  } catch {
    const problem = t`The sign-in did not finish. Try again.`
    return { signedIn: await session.isSignedIn(), justNow: false, problem }
  }
}

const zone = Intl.DateTimeFormat().resolvedOptions().timeZone

async function openHousehold(justNow: boolean): Promise<Household> {
  const [device] = await Promise.all([
    Device.open(() => {
      location.reload()
    }),
    loadRules(),
  ])
  const household = new Household(api, device, zone, { theme: personalTheme, language: personalLanguage })
  if (!justNow) await household.showSaved()
  void navigator.storage.persist()
  return household
}

const worker = import.meta.env.PROD
  ? navigator.serviceWorker.register('/worker.js', { updateViaCache: 'none' })
  : undefined
navigator.serviceWorker.addEventListener('message', ({ data }: MessageEvent<unknown>) => {
  if (typeof data !== 'object' || data === null || !('task' in data) || typeof data.task !== 'string') return
  go({ screen: 'task', task: data.task })
})
const reminders = new ReminderChannels(api, pushBrowser(worker))

const root = document.getElementById('root')
if (root === null) throw new Error('index.html has no root element')

await showLanguage()
const { signedIn, justNow, problem } = await arrive()
const household = signedIn ? await openHousehold(justNow) : undefined

createRoot(root).render(
  <StrictMode>
    <App
      session={session}
      household={household}
      reminders={reminders}
      problem={problem}
      zone={zone}
      clearDevice={clearDevice}
      goTo={(address) => {
        location.assign(address)
      }}
    />
  </StrictMode>,
)
