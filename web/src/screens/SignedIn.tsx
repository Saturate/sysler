import { type ReactNode, useState } from 'react'
import type { Api } from '../api/client'
import type { Action } from '../api/schema'
import { DeviceStatus } from '../device/DeviceStatus'
import { explain } from '../device/explain'
import type { Household } from '../device/household'
import { useHousehold } from '../device/useHousehold'
import { useRoute } from './route'
import { SettingsScreen } from './SettingsScreen'
import { Shell } from './Shell'
import { TodayScreen } from './TodayScreen'

interface Props {
  readonly api: Api
  readonly household: Household
  readonly zone: string
  readonly notices: ReactNode
  readonly onSignIn: () => void
  readonly onSignOut: () => void
}

export function SignedIn({ api, household, zone, notices: fromApp, onSignIn, onSignOut }: Props) {
  const state = useHousehold(household)
  const route = useRoute()
  const [refusal, setRefusal] = useState<string>()

  function submit(action: Action) {
    setRefusal(undefined)
    household.submit(action).then(
      (reply) => {
        if (reply.result === 'refused') setRefusal(`That was not done: ${explain(reply.why)}.`)
      },
      () => {
        setRefusal('This device could not save the change. Check that it has free space.')
      },
    )
  }

  const notices = (
    <>
      {fromApp}
      <DeviceStatus household={household} state={state} onSignInAgain={onSignIn} />
      {refusal !== undefined && (
        <div role="alert" className="notice">
          <p>{refusal}</p>
          <button
            type="button"
            className="button"
            onClick={() => {
              setRefusal(undefined)
            }}
          >
            OK
          </button>
        </div>
      )}
    </>
  )

  return (
    <Shell route={route}>
      {route.screen === 'settings' ? (
        <SettingsScreen state={state} notices={notices} onSignOut={onSignOut} />
      ) : (
        <TodayScreen api={api} household={household} state={state} zone={zone} submit={submit} notices={notices} />
      )}
    </Shell>
  )
}
