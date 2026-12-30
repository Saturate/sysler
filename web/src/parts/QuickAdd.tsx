import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type SubmitEvent, useId, useState } from 'react'
import type { Action, Due, Project } from '../api/schema'
import type { Household } from '../device/household'
import type { QuickAddReply } from '../rules/rules'
import { describeDue } from './dates'
import { describeRepeat, listed } from './describe'
import type { Submit } from './TaskRow'

const LAST_PROJECT = 'sysler-last-project'

interface Props {
  readonly household: Household
  readonly projects: readonly Project[]
  readonly today: string
  readonly dueWithoutDate: string | null
  readonly alsoFor?: (task: string) => readonly Action[]
  readonly label?: string
  readonly zone: string
  readonly submit: Submit
}

type Proposal = Omit<QuickAddReply, 'understood'>

export function actionsFor(proposal: Proposal, project: string, task: string): readonly Action[] {
  const { title, due, repeat, priority, labels } = proposal
  return [
    { type: 'create_task', task, project, title },
    ...(due == null ? [] : [{ type: 'set_due', task, due: { seen: null, to: due }, applies_to: 'this_occurrence' } as const]),
    ...(repeat == null ? [] : [{ type: 'set_repeat', task, repeat: { seen: null, to: repeat } } as const]),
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
  const { household, projects, today, dueWithoutDate, alsoFor, label, zone, submit } = props
  const [text, setText] = useState('')
  const [isPlain, setIsPlain] = useState(false)
  const [chosen, setChosen] = useState(() => localStorage.getItem(LAST_PROJECT))
  const about = useId()
  const project = projects.find(({ id }) => id === chosen) ?? projects[0]
  if (project === undefined) return null

  const understood = household.understand(text, project.id, zone)
  const usual: Due | null = dueWithoutDate === null ? null : { date: dueWithoutDate, time: null, zone }
  const proposal: Proposal | undefined =
    understood === undefined || isPlain
      ? { title: text.trim(), due: usual, labels: [] }
      : { ...understood, due: understood.due ?? usual }

  function add(event: SubmitEvent) {
    event.preventDefault()
    if (project === undefined || proposal === undefined || text.trim() === '') return
    const task = crypto.randomUUID()
    submit(...actionsFor(proposal, project.id, task), ...(alsoFor?.(task) ?? []))
    setText('')
    setIsPlain(false)
  }

  return (
    <form className="adding" onSubmit={add}>
      <input
        className="add"
        aria-label={label ?? t`Add a task`}
        aria-describedby={about}
        placeholder={label === undefined ? t`Add a task, like “call Mum friday at 18”` : t`Add a task`}
        maxLength={500}
        autoComplete="off"
        enterKeyHint="done"
        value={text}
        onChange={({ target }) => {
          setText(target.value)
        }}
      />
      <p id={about} role="status" className="understood">
        {text.trim() !== '' && (
          <>
            <strong>{proposal.title}</strong>: {preview(proposal, today, zone)}
          </>
        )}
      </p>
      {text.trim() !== '' && (
        <div className="choice">
          {projects.length > 1 && <select
            aria-label={t`Project`}
            value={project.id}
            onChange={({ target }) => {
              setChosen(target.value)
              localStorage.setItem(LAST_PROJECT, target.value)
            }}
          >
            {projects.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </select>}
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
