import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type ReactNode, useEffect, useState } from 'react'
import type { Action } from '../api/schema'
import { DeviceStatus } from '../device/DeviceStatus'
import { explain } from '../device/explain'
import type { Household } from '../device/household'
import type { ReminderChannels } from '../device/reminderChannels'
import { useHousehold } from '../device/useHousehold'
import { whatWasDone } from '../device/whatWasDone'
import { Drawn } from '../parts/Drawn'
import type { Submit } from '../parts/TaskRow'
import { BoardScreen } from './BoardScreen'
import { NewProjectScreen } from './NewProjectScreen'
import { ProjectScreen } from './ProjectScreen'
import { useRoute } from './route'
import { SearchScreen } from './SearchScreen'
import { SettingsScreen } from './SettingsScreen'
import { Shell } from './Shell'
import { TaskScreen } from './task/TaskScreen'
import { TodayScreen } from './TodayScreen'
import { TrashScreen } from './TrashScreen'
import { MonthScreen } from './MonthScreen'
import { WeekScreen } from './WeekScreen'

const UNDO_SHOWN_MS = 20_000

interface Done {
  readonly what: string
  readonly ids: readonly string[]
}

interface Props {
  readonly household: Household
  readonly reminders: ReminderChannels
  readonly zone: string
  readonly notices: ReactNode
  readonly onSignIn: () => void
  readonly onSignOut: () => void
}

export function SignedIn({ household, reminders, zone, notices: fromApp, onSignIn, onSignOut }: Props) {
  const state = useHousehold(household)
  const route = useRoute()
  const [refusal, setRefusal] = useState<string>()

  const [done, setDone] = useState<Done>()

  useEffect(() => {
    if (done === undefined) return
    const timer = setTimeout(() => {
      setDone(undefined)
    }, UNDO_SHOWN_MS)
    return () => {
      clearTimeout(timer)
    }
  }, [done])

  async function save(...actions: readonly Action[]): Promise<void> {
    const what = whatWasDone(actions, [...state.tasks, ...state.trash])
    setRefusal(undefined)
    setDone(undefined)
    try {
      const reply = await household.submit(...actions)
      if (reply.result === 'refused') {
        const reason = explain(reply.why)
        setRefusal(t`That was not done: ${reason}.`)
        return
      }
      const ids = reply.ids.filter((_, position) => {
        const action = actions[position]
        return action !== undefined && 'task' in action
      })
      if (what !== undefined) setDone({ what, ids })
    } catch {
      setRefusal(t`This device could not save the change. Check that it has free space.`)
    }
  }

  const submit: Submit = (...actions) => {
    void save(...actions)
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
    <Shell route={route} projects={state.projects}>
      {route.screen === 'settings' && (
        <SettingsScreen
          household={household}
          reminders={reminders}
          state={state}
          notices={notices}
          onSignOut={onSignOut}
        />
      )}
      {route.screen === 'today' && (
        <TodayScreen household={household} state={state} zone={zone} submit={submit} notices={notices} />
      )}
      {route.screen === 'week' && (
        <WeekScreen
          startsOn={route.day}
          household={household}
          state={state}
          zone={zone}
          submit={submit}
          save={save}
          notices={notices}
        />
      )}
      {route.screen === 'month' && (
        <MonthScreen
          picked={route.day}
          household={household}
          state={state}
          zone={zone}
          submit={submit}
          save={save}
          notices={notices}
        />
      )}
      {route.screen === 'board' && (
        <BoardScreen
          id={route.project}
          household={household}
          state={state}
          zone={zone}
          submit={submit}
          save={save}
          explain={setRefusal}
          notices={notices}
        />
      )}
      {route.screen === 'search' && (
        <SearchScreen household={household} state={state} zone={zone} submit={submit} notices={notices} />
      )}
      {route.screen === 'trash' && <TrashScreen state={state} submit={submit} notices={notices} />}
      {route.screen === 'new-project' && <NewProjectScreen submit={submit} notices={notices} />}
      {route.screen === 'project' && (
        <ProjectScreen key={route.project} id={route.project} state={state} submit={submit} notices={notices} />
      )}
      {route.screen === 'task' && (
        <TaskScreen
          key={route.task}
          id={route.task}
          state={state}
          zone={zone}
          submit={submit}
          save={save}
          notices={notices}
        />
      )}
      <div role="status" className={done === undefined ? undefined : 'undo'}>
        {done !== undefined && (
          <>
            <span><Drawn text={done.what} /></span>
            <button
              type="button"
              className="button"
              onClick={() => {
                submit(...done.ids.toReversed().map((action): Action => ({ type: 'undo', action })))
              }}
            >
              <Trans>Undo</Trans>
            </button>
          </>
        )}
      </div>
    </Shell>
  )
}
