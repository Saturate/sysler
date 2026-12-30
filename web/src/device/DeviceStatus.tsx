import { plural, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { explain } from './explain'
import type { Household, HouseholdState } from './household'

interface Props {
  readonly household: Household
  readonly state: HouseholdState
  readonly onSignInAgain: () => void
}

function counted(changes: number): string {
  return plural(changes, { one: '# change', other: '# changes' })
}

function statusOf({ link, unsent }: HouseholdState): string | undefined {
  const waiting = unsent > 0
  const changes = counted(unsent)
  switch (link) {
    case 'checking':
    case 'up_to_date':
      return undefined
    case 'out_of_reach':
      return waiting ? t`Offline. ${changes} not sent yet.` : t`Offline. This is what was last saved here.`
    case 'sign_in_needed':
      return waiting
        ? t`Your sign-in has run out. Sign in again to send ${changes}.`
        : t`Your sign-in has run out.`
    case 'not_allowed':
      return t`Sysler was not allowed to do this. Sign in again and allow sysler:read and sysler:write.`
    case 'device_trouble':
      return t`This device could not save what the server sent. Check that it has free space.`
  }
}

export function DeviceStatus({ household, state, onSignInAgain }: Props) {
  const status = statusOf(state)
  const titles = new Map([...state.tasks, ...state.trash].map(({ id, title }) => [id, title]))
  return (
    <>
      <div role="status" className={status === undefined ? undefined : 'notice'}>
        {status !== undefined && <p>{status}</p>}
        {(state.link === 'sign_in_needed' || state.link === 'not_allowed') && (
          <button type="button" className="button" onClick={onSignInAgain}>
            <Trans>Sign in again</Trans>
          </button>
        )}
      </div>
      {state.refused.map(({ id, action, why }) => {
        const title = 'task' in action ? titles.get(action.task) : undefined
        const reason = explain(why)
        return (
          <div role="alert" className="notice" key={id}>
            <p>
              {title === undefined ? (
                <Trans>A change was not made: {reason}.</Trans>
              ) : (
                <Trans>
                  A change to “{title}” was not made: {reason}.
                </Trans>
              )}
            </p>
            <button type="button" className="button" onClick={() => void household.forgetRefused(id)}>
              OK
            </button>
          </div>
        )
      })}
    </>
  )
}
