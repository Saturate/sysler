import { i18n } from '@lingui/core'
import { t } from '@lingui/core/macro'
import { I18nProvider } from '@lingui/react'
import { Plural, Trans } from '@lingui/react/macro'
import { useState } from 'react'
import type { Household } from './device/household'
import type { ReminderChannels } from './device/reminderChannels'
import { RemindersStopped, useRenewedReminders } from './device/RemindersStopped'
import { useLanguage } from './look/language'
import type { Session } from './session/session'
import { Shell } from './screens/Shell'
import { SignedIn } from './screens/SignedIn'
import { StartScreen } from './screens/StartScreen'

const LONGEST_GOODBYE_MS = 3000

interface Props {
  readonly session: Session
  readonly household: Household | undefined
  readonly reminders: ReminderChannels
  readonly problem?: string | undefined
  readonly zone: string
  readonly clearDevice: () => Promise<void>
  readonly goTo: (address: URL) => void
}

export function App(props: Props) {
  return (
    <I18nProvider i18n={i18n}>
      <InAnyLanguage {...props} />
    </I18nProvider>
  )
}

function InAnyLanguage({ session, household: opened, reminders, problem: problemOnArrival, zone, clearDevice, goTo }: Props) {
  useLanguage()
  const [household, setHousehold] = useState(opened)
  const [problem, setProblem] = useState(problemOnArrival)
  const [isSigningOut, setIsSigningOut] = useState(false)
  const [unsentAtSignOut, setUnsentAtSignOut] = useState(0)
  useRenewedReminders(reminders, household !== undefined)

  async function signIn() {
    setProblem(undefined)
    try {
      goTo(await session.signInAddress())
    } catch {
      setProblem(t`The sign-in page could not be reached. Check your connection and try again.`)
    }
  }

  async function signOut() {
    household?.stop()
    setHousehold(undefined)
    setUnsentAtSignOut(0)
    setIsSigningOut(true)
    try {
      await Promise.race([reminders.forgetHere(), new Promise((resolve) => setTimeout(resolve, LONGEST_GOODBYE_MS))])
      const { serverTold } = await session.signOut(clearDevice)
      setProblem(serverTold ? undefined : t`You are signed out here, but the sign-in server could not be told.`)
    } catch {
      setProblem(t`Some data could not be removed from this device. Clear this site’s data in the browser settings.`)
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
      <Shell route={undefined} projects={[]}>
        <StartScreen notices={trouble} isSigningOut={isSigningOut} onSignIn={() => void signIn()} />
      </Shell>
    )
  }

  return (
    <SignedIn
      household={household}
      reminders={reminders}
      zone={zone}
      notices={
        <>
          {trouble}
          <RemindersStopped reminders={reminders} />
          {unsentAtSignOut > 0 && (
            <div role="alertdialog" aria-label={t`Changes not sent`} className="notice">
              <p><Plural
                  value={unsentAtSignOut}
                  one="# of your changes has not been sent. Signing out now loses it."
                  other="# of your changes have not been sent. Signing out now loses them."
                /></p>
              <button
                type="button"
                className="button"
                onClick={() => {
                  setUnsentAtSignOut(0)
                }}
              >
                <Trans>Stay signed in</Trans>
              </button>
              <button type="button" className="button" onClick={() => void signOut()}>
                <Trans>Sign out and lose them</Trans>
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
