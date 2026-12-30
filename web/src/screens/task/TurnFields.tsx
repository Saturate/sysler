import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { Project, Task, Turns } from '../../api/schema'
import type { HouseholdState } from '../../device/household'
import { canChange, nameInText, nameOf, nextInTurn } from '../../parts/people'
import type { Submit } from '../../parts/TaskRow'

interface Props {
  readonly task: Task
  readonly project: Project
  readonly state: HouseholdState
  readonly isDisabled: boolean
  readonly submit: Submit
}

export function TurnFields({ task, project, state, isDisabled, submit }: Props) {
  if (task.repeat == null) return null
  const { turns } = task.repeat
  const able = Object.keys(project.members).filter((user) => canChange(project, user))
  if (turns === null && able.length < 2) return null
  const save = (to: Turns | null) => {
    submit({ type: 'set_turns', task: task.id, turns: { seen: turns, to } })
  }
  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Taking turns</Trans></legend>
      {turns === null ? (
        <button
          type="button"
          className="button"
          onClick={() => {
            const first = [...task.assignees, state.me?.id].find((user) => user !== undefined && able.includes(user)) ?? able[0]
            if (first !== undefined) save({ order: [first, ...able.filter((user) => user !== first)], now: first })
          }}
        >
          <Trans>Take turns</Trans>
        </button>
      ) : (
        <Order turns={turns} able={able} project={project} state={state} isDisabled={isDisabled} save={save} />
      )}
    </fieldset>
  )
}

interface OrderProps extends Omit<Props, 'task' | 'submit'> {
  readonly turns: Turns
  readonly able: readonly string[]
  readonly save: (to: Turns | null) => void
}

function Order({ turns, able, project, state, isDisabled, save }: OrderProps) {
  const { order, now } = turns
  const next = nextInTurn(turns, project)
  const waiting = able.filter((user) => !order.includes(user))
  return (
    <>
      <p><Trans>When it is done, the next one goes to the next person.</Trans></p>
      <ol className="turns">
        {order.map((user, place) => {
          const name = nameInText(user, state)
          const above = order[place - 1]
          return (
            <li key={user} className="choice">
              <span className={user === now ? 'now' : ''}>{nameOf(user, state)}</span>
              {user === now && <span><Trans>this time</Trans></span>}
              {user === next && <span><Trans>next time</Trans></span>}
              {!isDisabled && user !== now && canChange(project, user) && (
                <button
                  type="button"
                  className="remove"
                  onClick={() => {
                    save({ order, now: user })
                  }}
                >
                  {user === state.me?.id ? t`I’ll take this one` : t`Give this one to ${name}`}
                </button>
              )}
              {!isDisabled && above !== undefined && order.length > 2 && (
                <button
                  type="button"
                  className="remove"
                  aria-label={t`Move ${name} up`}
                  onClick={() => {
                    save({ order: [...order.slice(0, place - 1), user, above, ...order.slice(place + 1)], now })
                  }}
                >
                  <Trans>Move up</Trans>
                </button>
              )}
              {!isDisabled && user !== now && order.length > 2 && (
                <button
                  type="button"
                  className="remove"
                  aria-label={t`Leave ${name} out`}
                  onClick={() => {
                    save({ order: order.filter((other) => other !== user), now })
                  }}
                >
                  <Trans>Leave out</Trans>
                </button>
              )}
            </li>
          )
        })}
      </ol>
      {!isDisabled && (
        <div className="choice">
          {waiting.map((user) => (
            <button
              key={user}
              type="button"
              className="button"
              onClick={() => {
                save({ order: [...order, user], now })
              }}
            >
              {t`Add ${nameInText(user, state)}`}
            </button>
          ))}
          <button
            type="button"
            className="button"
            onClick={() => {
              save(null)
            }}
          >
            <Trans>Stop taking turns</Trans>
          </button>
        </div>
      )}
    </>
  )
}
