import { explain } from './explain'
import type { Household, HouseholdState } from './household'

interface Props {
  readonly household: Household
  readonly state: HouseholdState
  readonly onSignInAgain: () => void
}

function counted(changes: number): string {
  return changes === 1 ? '1 change' : `${changes} changes`
}

function statusOf({ link, unsent }: HouseholdState): string | undefined {
  const waiting = unsent > 0
  switch (link) {
    case 'checking':
    case 'up_to_date':
      return waiting ? `Sending ${counted(unsent)}` : undefined
    case 'out_of_reach':
      return waiting ? `Offline. ${counted(unsent)} not sent yet.` : 'Offline. This is what was last saved here.'
    case 'sign_in_needed':
      return waiting
        ? `Your sign-in has run out. Sign in again to send ${counted(unsent)}.`
        : 'Your sign-in has run out.'
    case 'not_allowed':
      return 'Sysler was not allowed to do this. Sign in again and allow sysler:read and sysler:write.'
    case 'device_trouble':
      return 'This device could not save what the server sent. Check that it has free space.'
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
            Sign in again
          </button>
        )}
      </div>
      {state.refused.map(({ id, action, why }) => {
        const title = 'task' in action ? titles.get(action.task) : undefined
        return (
          <div role="alert" className="notice" key={id}>
            <p>
              A change {title === undefined ? '' : `to “${title}” `}was not made: {explain(why)}.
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
