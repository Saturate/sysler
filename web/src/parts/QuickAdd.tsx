import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { CalendarDays, Flag, Folder, User } from 'lucide-react'
import { type KeyboardEvent, type SubmitEvent, useId, useRef, useState } from 'react'
import type { Action, Due, Priority, Project } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import type { QuickAddReply } from '../rules/rules'
import { briefDue, clock, describeDue } from './dates'
import { dayChoices } from './dayChoices'
import { capitalised, describeRepeat, listed } from './describe'
import { Drawn } from './Drawn'
import { Opener } from './Opener'
import { Options } from './Options'
import { nameInText, nameOf } from './people'
import { PriorityName, PriorityOptions } from './PriorityOptions'
import type { Submit } from './TaskRow'

const LAST_PROJECT = 'sysler-last-project'

interface Props {
  readonly household: Household
  readonly state: HouseholdState
  readonly projects: readonly Project[]
  readonly today: string
  readonly dueWithoutDate: string | null
  readonly alsoFor?: (task: string) => readonly Action[]
  readonly label?: string
  readonly zone: string
  readonly submit: Submit
}

type Proposal = Omit<QuickAddReply, 'understood'>

interface Picked {
  readonly due?: Due | null
  readonly priority?: Priority
}

const NOTHING_PICKED: Picked = {}
const NOBODY: readonly string[] = []

function datesFor({ due, repeat }: Proposal, read: Due | null, task: string): readonly Action[] {
  if (due == null) return []
  const setDue = (seen: Due | null, to: Due): Action => ({ type: 'set_due', task, due: { seen, to }, applies_to: 'this_occurrence' })
  if (repeat == null) return [setDue(null, due)]
  const first = { ...due, date: read?.date ?? due.date }
  return [
    setDue(null, first),
    { type: 'set_repeat', task, repeat: { seen: null, to: repeat } },
    ...(first.date === due.date ? [] : [setDue(first, due)]),
  ]
}

function actionsFor(proposal: Proposal, read: Due | null, project: string, task: string): readonly Action[] {
  const { title, priority, labels } = proposal
  return [
    { type: 'create_task', task, project, title },
    ...datesFor(proposal, read, task),
    ...(priority == null || priority === 'normal'
      ? []
      : [{ type: 'set_priority', task, priority: { seen: 'normal', to: priority } } as const]),
    ...labels.flatMap(({ id, name }): readonly Action[] => {
      if (id != null) return [{ type: 'set_label', task, label: id, on: true }]
      const label = crypto.randomUUID()
      return [
        { type: 'add_label', project, label, name },
        { type: 'set_label', task, label, on: true },
      ]
    }),
  ]
}

function preview({ due, repeat, priority, labels }: Proposal, day: string, zone: string): string {
  const [known, created] = [labels.filter(({ id }) => id != null), labels.filter(({ id }) => id == null)]
  const names = (some: Proposal['labels']) => listed(some.map(({ name }) => name))
  const [knownNames, newNames] = [names(known), names(created)]
  return [
    ...(due == null ? [] : [describeDue(due, day, zone)]),
    ...(repeat == null ? [] : [describeRepeat(repeat)]),
    ...(priority === 'high' ? [t`high priority`] : []),
    ...(priority === 'low' ? [t`low priority`] : []),
    ...(known.length === 0 ? [] : [t`label ${knownNames}`]),
    ...(created.length === 0 ? [] : [t`new label ${newNames}`]),
  ].join(', ')
}

export function QuickAdd(props: Props) {
  const { household, state, projects, today, dueWithoutDate, alsoFor, label, zone, submit } = props
  const [text, setText] = useState('')
  const [isPlain, setIsPlain] = useState(false)
  const [picked, setPicked] = useState(NOTHING_PICKED)
  const [helpers, setHelpers] = useState(NOBODY)
  const [chosen, setChosen] = useState(() => localStorage.getItem(LAST_PROJECT))
  const about = useId()
  const input = useRef<HTMLInputElement>(null)
  const project = projects.find(({ id }) => id === chosen) ?? projects[0]
  if (project === undefined) return null

  const understood = household.understand(text, project.id, zone)
  const usual: Due | null = dueWithoutDate === null ? null : { date: dueWithoutDate, time: null, zone }
  const read: Proposal =
    understood === undefined || isPlain
      ? { title: text.trim(), due: usual, labels: [] }
      : { ...understood, due: understood.due ?? usual }
  const wanted: Proposal = { ...read, ...picked }
  const proposal: Proposal = wanted.due == null ? { ...wanted, repeat: null } : wanted
  const dueName = proposal.due == null ? undefined : capitalised(briefDue(proposal.due, today, zone))
  const people = helpers.filter((user) => project.members[user] !== undefined)
  const names = listed(people.map((user) => nameInText(user, state)))
  const pick = (more: Partial<Picked>) => {
    setPicked({ ...picked, ...more })
  }

  function write(next: string) {
    setText(next)
    if (next.trim() !== '') return
    setPicked(NOTHING_PICKED)
    setHelpers(NOBODY)
    setIsPlain(false)
  }

  function add(event: SubmitEvent) {
    event.preventDefault()
    if (project === undefined || text.trim() === '') return
    const task = crypto.randomUUID()
    submit(
      ...actionsFor(proposal, read.due ?? null, project.id, task),
      ...people.map((user): Action => ({ type: 'set_assignee', task, user, assigned: true })),
      ...(alsoFor?.(task) ?? []),
    )
    write('')
    input.current?.focus()
  }

  return (
    <form className="adding" onSubmit={add}>
      <input
        ref={input}
        className="add"
        aria-label={label ?? t`Add a task`}
        aria-describedby={about}
        placeholder={label === undefined ? t`Add a task, like “call Mum friday at 18”` : t`Add a task`}
        maxLength={500}
        autoComplete="off"
        enterKeyHint="done"
        value={text}
        onChange={({ target }) => {
          write(target.value)
        }}
      />
      <p id={about} role="status" className="understood">
        {text.trim() !== '' && (
          <>
            <strong><Drawn text={proposal.title} /></strong>: {preview(proposal, today, zone)}
          </>
        )}
      </p>
      {text.trim() !== '' && (
        <div className="choice">
          <Opener
            label={t`Due`}
            name={dueName === undefined ? undefined : t`Due: ${dueName}`}
            className="chip"
            face={
              <>
                <CalendarDays className="sign" /> {dueName ?? t`Date`}
              </>
            }
          >
            {(close) => (
              <PickDue
                due={proposal.due ?? null}
                today={today}
                zone={zone}
                onPick={(due) => {
                  pick({ due })
                }}
                onDone={close}
              />
            )}
          </Opener>
          <Opener
            label={t`Who`}
            name={people.length === 0 ? undefined : t`Who: ${names}`}
            className="chip"
            face={
              <>
                <User className="sign" />{' '}
                {people.length === 0 ? t`Who` : capitalised(names)}
              </>
            }
          >
            {() => (
              <fieldset onKeyDown={tickWithEnter}>
                <legend><Trans>Who does it</Trans></legend>
                <div className="choice">
                  {Object.keys(project.members).map((user) => (
                    <label key={user}>
                      <input
                        type="checkbox"
                        checked={people.includes(user)}
                        onChange={({ target }) => {
                          setHelpers(target.checked ? [...people, user] : people.filter((other) => other !== user))
                        }}
                      />
                      {nameOf(user, state)}
                    </label>
                  ))}
                </div>
              </fieldset>
            )}
          </Opener>
          <Opener
            label={t`Priority`}
            className="chip"
            face={proposal.priority == null || proposal.priority === 'normal' ? <><Flag className="sign" /> {t`Priority`}</> : <PriorityName priority={proposal.priority} />}
          >
            {(close) => (
              <PriorityOptions
                current={proposal.priority ?? 'normal'}
                onPick={(priority) => {
                  pick({ priority })
                  close()
                }}
              />
            )}
          </Opener>
          {projects.length > 1 && (
            <Opener label={t`Project`} className="chip" face={<><Folder className="sign" /> <Drawn text={project.name} /></>}>
              {(close) => (
                <Options
                  label={t`Project`}
                  options={projects.map(({ id, name }) => ({ id, name: <Drawn text={name} /> }))}
                  current={project.id}
                  onPick={(id) => {
                    setChosen(id)
                    localStorage.setItem(LAST_PROJECT, id)
                    close()
                  }}
                />
              )}
            </Opener>
          )}
          {understood !== undefined && understood.understood.length > 0 && (
            <label>
              <input
                type="checkbox"
                checked={isPlain}
                onChange={({ target }) => {
                  setIsPlain(target.checked)
                }}
              />
              <Trans>Use the text as written</Trans>
            </label>
          )}
          <button type="submit" className="button main">
            <Trans>Add</Trans>
          </button>
        </div>
      )}
    </form>
  )
}

function tickWithEnter(event: KeyboardEvent) {
  if (event.key !== 'Enter' || !(event.target instanceof HTMLInputElement)) return
  event.preventDefault()
  event.target.click()
}

interface PickDueProps {
  readonly due: Due | null
  readonly today: string
  readonly zone: string
  readonly onPick: (due: Due | null) => void
  readonly onDone: () => void
}

function PickDue({ due, today, zone, onPick, onDone }: PickDueProps) {
  const [halfWritten, setHalfWritten] = useState<Due>()
  const { date, time = null } = halfWritten ?? due ?? { date: '' }
  const pick = (day: string, at: string | null) => {
    const next = { date: day, time: at, zone: due?.zone ?? zone }
    setHalfWritten(day === '' ? next : undefined)
    if (day !== '') onPick(next)
  }
  return (
    <fieldset
      onKeyDown={(event) => {
        if (event.key !== 'Enter' || !(event.target instanceof HTMLInputElement)) return
        event.preventDefault()
        onDone()
      }}
    >
      <legend><Trans>Due</Trans></legend>
      <Options
        label={t`Pick a day`}
        options={due === null ? dayChoices(today) : [...dayChoices(today), { id: '', name: t`No date` }]}
        current={date}
        onPick={(day) => {
          if (day === '') onPick(null)
          else pick(day, time)
          onDone()
        }}
      />
      <div className="choice">
        <input
          type="date"
          aria-label={t`Due date`}
          value={date}
          onChange={({ target }) => {
            pick(target.value, time)
          }}
        />
        <input
          type="time"
          aria-label={t`Due time`}
          value={time === null ? '' : clock(time)}
          disabled={due === null}
          onChange={({ target }) => {
            pick(date, target.value === '' ? null : target.value)
          }}
        />
      </div>
    </fieldset>
  )
}
