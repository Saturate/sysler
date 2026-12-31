import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type ReactNode, useRef, useState } from 'react'
import type { Priority, Project, Task } from '../../api/schema'
import type { HouseholdState } from '../../device/household'
import { AddLine } from '../../parts/AddLine'
import { briefDue, dayIn } from '../../parts/dates'
import { capitalised, describeRepeat, listed } from '../../parts/describe'
import { Flag } from '../../parts/Flag'
import { Opener } from '../../parts/Opener'
import { Options } from '../../parts/Options'
import { nameInText, nameOf, nextInTurn } from '../../parts/people'
import { remindedAt } from '../../parts/remindedAt'
import { mayEdit, type Submit } from '../../parts/TaskRow'
import { before, ReminderFields, untilItIsDone } from './ReminderFields'
import { TurnFields } from './TurnFields'
import { DueFields, RepeatFields } from './WhenFields'

const PRIORITIES = ['high', 'normal', 'low'] as const satisfies readonly Priority[]
const PRIORITY_NAMES: Record<Priority, MessageDescriptor> = { high: msg`High`, normal: msg`Normal`, low: msg`Low` }

interface Props {
  readonly task: Task
  readonly project: Project
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
}

export function Facts({ task, project, state, zone, submit }: Props) {
  const [showsAll, setShowsAll] = useState(false)
  const list = useRef<HTMLUListElement>(null)
  const isReadOnly = !mayEdit(state, project.id)
  const { due, repeat, priority } = task
  const today = dayIn(zone)
  const labels = Object.entries(project.board.labels)
    .filter(([label]) => task.labels.includes(label))
    .map(([, name]) => name)
    .sort((one, other) => one.localeCompare(other))
  const part = { task, project, isDisabled: isReadOnly, submit }

  return (
    <ul ref={list} tabIndex={-1} className={showsAll ? 'facts all' : 'facts'} aria-label={t`Details`}>
      <Fact name={t`Due`} isReadOnly={isReadOnly} value={due == null ? undefined : capitalised(briefDue(due, today, zone))}>
        {(close) => <DueFields task={task} zone={zone} today={today} isDisabled={isReadOnly} submit={submit} onSaved={close} />}
      </Fact>
      <Fact
        name={t`Repeat`}
        isReadOnly={isReadOnly}
        value={repeat == null ? undefined : capitalised(describeRepeat(repeat.rule))}
      >
        {(close) => (
          <RepeatFields task={task} isDisabled={isReadOnly || task.status.state === 'done'} submit={submit} onSaved={close} />
        )}
      </Fact>
      <Fact name={t`Reminder`} isReadOnly={isReadOnly} isNamed value={whenReminded(task, project, isReadOnly, today, zone)}>
        {() => <ReminderFields {...part} />}
      </Fact>
      <Fact name={t`Who`} isReadOnly={isReadOnly} value={whoDoes(task, project, state)}>
        {() => (
          <>
            <People {...part} state={state} />
            <TurnFields {...part} state={state} />
          </>
        )}
      </Fact>
      <Fact name={t`Project`} isReadOnly={isReadOnly} value={project.name}>
        {(close) => (
          <Options
            label={t`Project`}
            current={project.id}
            options={state.projects.filter((one) => one.id === project.id || (!one.archived && mayEdit(state, one.id)))}
            onPick={(to) => {
              if (to !== project.id) submit({ type: 'move_task', task: task.id, project: { seen: project.id, to } })
              close()
            }}
          />
        )}
      </Fact>
      <Fact
        name={t`Priority`}
        isReadOnly={isReadOnly}
        isNamed
        value={
          priority === 'normal' ? undefined : (
            <>
              <Flag priority={priority} /> {i18n._(PRIORITY_NAMES[priority])}
            </>
          )
        }
      >
        {(close) => (
          <Options
            label={t`Priority`}
            current={priority}
            options={PRIORITIES.map((id) => ({
              id,
              name: (
                <>
                  <Flag priority={id} /> {i18n._(PRIORITY_NAMES[id])}
                </>
              ),
            }))}
            onPick={(picked) => {
              const to = PRIORITIES.find((known) => known === picked)
              if (to !== undefined && to !== priority) {
                submit({ type: 'set_priority', task: task.id, priority: { seen: priority, to } })
              }
              close()
            }}
          />
        )}
      </Fact>
      <Fact name={t`Labels`} isReadOnly={isReadOnly} value={labels.length === 0 ? undefined : labels.join(', ')}>
        {() => <Labels {...part} />}
      </Fact>
      {!isReadOnly && !showsAll && (
        <li className="more">
          <button
            type="button"
            onClick={() => {
              setShowsAll(true)
              list.current?.focus()
            }}
          >
            <Trans>+ More</Trans>
          </button>
        </li>
      )}
    </ul>
  )
}

function whenReminded(task: Task, project: Project, isAll: boolean, today: string, zone: string): string | undefined {
  const { due, reminder } = task
  if (due == null || reminder === null) return undefined
  const { minutes_before: minutes, nag_every_minutes: again } = reminder
  const at = remindedAt(due, project.reminders.whole_day_tasks_at, minutes)
  const first = at === undefined ? before(minutes) : capitalised(briefDue(at, today, zone))
  return isAll && again !== null ? `${first}. ${untilItIsDone(again)}` : first
}

function whoDoes(task: Task, project: Project, state: HouseholdState): string | undefined {
  if (task.assignees.length === 0) return undefined
  const names = capitalised(listed(task.assignees.map((user) => nameInText(user, state))))
  const turns = task.repeat?.turns
  const next = turns == null ? undefined : nextInTurn(turns, project)
  if (next === undefined) return names
  const then = nameInText(next, state)
  return t`${names}, then ${then}`
}

interface FactProps {
  readonly name: string
  readonly value: ReactNode
  readonly isReadOnly: boolean
  readonly isNamed?: boolean
  readonly children: (close: () => void) => ReactNode
}

function Fact({ name, value, isReadOnly, isNamed = false, children }: FactProps) {
  const isUnset = value === undefined
  if (isUnset && isReadOnly) return null
  const face = (
    <>
      <span className="key">{name}</span> <span className="value">{value ?? t`+ Add`}</span>
    </>
  )
  const kind = ['fact', ...(isUnset ? ['unset'] : []), ...(isNamed ? ['named'] : [])].join(' ')
  return (
    <li className={kind}>
      {isReadOnly ? (
        <div className="face-of-fact">{face}</div>
      ) : (
        <Opener label={name} className="face-of-fact" face={face}>
          {children}
        </Opener>
      )}
    </li>
  )
}

interface PartProps {
  readonly task: Task
  readonly project: Project
  readonly isDisabled: boolean
  readonly submit: Submit
}

function People({ task, project, state, isDisabled, submit }: PartProps & { readonly state: HouseholdState }) {
  const people = [...new Set([...Object.keys(project.members), ...task.assignees])]
  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Who does it</Trans></legend>
      <div className="choice">
        {people.map((user) => (
          <label key={user}>
            <input
              type="checkbox"
              checked={task.assignees.includes(user)}
              onChange={({ target }) => {
                submit({ type: 'set_assignee', task: task.id, user, assigned: target.checked })
              }}
            />
            {nameOf(user, state)}
          </label>
        ))}
      </div>
    </fieldset>
  )
}

function Labels({ task, project, isDisabled, submit }: PartProps) {
  const labels = Object.entries(project.board.labels).sort(([, one], [, other]) => one.localeCompare(other))
  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Labels</Trans></legend>
      <div className="choice">
        {labels.map(([label, name]) => (
          <label key={label}>
            <input
              type="checkbox"
              checked={task.labels.includes(label)}
              onChange={({ target }) => {
                submit({ type: 'set_label', task: task.id, label, on: target.checked })
              }}
            />
            {name}
          </label>
        ))}
      </div>
      <AddLine
        label={t`New label`}
        onAdd={(name) => {
          const label = crypto.randomUUID()
          submit(
            { type: 'add_label', project: project.id, label, name },
            { type: 'set_label', task: task.id, label, on: true },
          )
        }}
      />
    </fieldset>
  )
}
