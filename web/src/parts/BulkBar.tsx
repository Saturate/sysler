import { t } from '@lingui/core/macro'
import { Plural, Trans } from '@lingui/react/macro'
import { useState } from 'react'
import type { Action, Task } from '../api/schema'
import type { HouseholdState } from '../device/household'
import { moveDue } from './moveDue'
import type { Selection } from './selection'
import { mayEdit, type Submit } from './TaskRow'

interface Props {
  readonly selection: Selection
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly columns?: readonly { readonly id: string; readonly name: string }[]
  readonly onColumn?: (tasks: readonly Task[], column: string) => void
}

export function BulkBar({ selection, state, zone, submit, columns = [], onColumn }: Props) {
  const [date, setDate] = useState('')
  const tasks = state.tasks.filter(({ id }) => selection.ids.has(id))
  const [first] = tasks
  const isOneProject = tasks.every(({ project }) => project === first?.project)
  const labels = isOneProject ? state.projects.find(({ id }) => id === first?.project)?.board.labels : undefined
  const isEmpty = tasks.length === 0

  if (!selection.isOn) {
    return (
      <button type="button" className="quiet" onClick={selection.start}>
        <Trans>Select several</Trans>
      </button>
    )
  }

  function change(change: (task: Task) => Action | undefined) {
    const actions = tasks.map(change).filter((action) => action !== undefined)
    if (actions.length > 0) submit(...actions)
    selection.stop()
  }

  return (
    <div className="bulk" role="group" aria-label={t`Change the selected tasks`}>
      <strong role="status"><Plural value={tasks.length} one="# task selected" other="# tasks selected" /></strong>
      <button
        type="button"
        className="button"
        disabled={isEmpty}
        onClick={() => {
          const completed_at = new Date().toISOString()
          change(({ id, status }) =>
            status.state === 'open' ? { type: 'complete_task', task: id, completed_at } : undefined,
          )
        }}
      >
        <Trans>Done</Trans>
      </button>
      <span className="pair">
        <input
          type="date"
          aria-label={t`New date for the selected tasks`}
          value={date}
          disabled={isEmpty}
          onChange={({ target }) => {
            setDate(target.value)
          }}
        />
        {date !== '' && (
          <button
            type="button"
            className="button"
            disabled={isEmpty}
            onClick={() => {
              change((task) => moveDue(task, date, zone))
            }}
          >
            <Trans>Move to this date</Trans>
          </button>
        )}
      </span>
      {onColumn !== undefined && columns.length > 0 && (
        <Pick
          name={t`Move to column`}
          options={columns.map(({ id, name }) => ({ value: id, name }))}
          isDisabled={isEmpty}
          onPick={(column) => {
            onColumn(tasks, column)
            selection.stop()
          }}
        />
      )}
      <Pick
        name={t`Move to project`}
        options={state.projects
          .filter(({ id, archived }) => !archived && mayEdit(state, id))
          .map(({ id, name }) => ({ value: id, name }))}
        isDisabled={isEmpty}
        onPick={(to) => {
          change(({ id, project }) =>
            project === to ? undefined : { type: 'move_task', task: id, project: { seen: project, to } },
          )
        }}
      />
      {labels !== undefined && Object.keys(labels).length > 0 && (
        <Pick
          name={t`Change label`}
          options={Object.entries(labels).flatMap(([label, name]) => [
            { value: `on ${label}`, name: t`Add ${name}` },
            { value: `off ${label}`, name: t`Remove ${name}` },
          ])}
          isDisabled={isEmpty}
          onPick={(picked) => {
            const [turn, label = ''] = picked.split(' ')
            change(({ id }) => ({ type: 'set_label', task: id, label, on: turn === 'on' }))
          }}
        />
      )}
      <button
        type="button"
        className="button"
        disabled={isEmpty}
        onClick={() => {
          change(({ id }) => ({ type: 'delete_task', task: id }))
        }}
      >
        <Trans>Move to the trash</Trans>
      </button>
      <button type="button" className="button" onClick={selection.stop}>
        <Trans>Cancel</Trans>
      </button>
    </div>
  )
}

interface PickProps {
  readonly name: string
  readonly options: readonly { readonly value: string; readonly name: string }[]
  readonly isDisabled?: boolean
  readonly label?: string
  readonly onPick: (value: string) => void
}

export function Pick({ name, options, isDisabled = false, label = name, onPick }: PickProps) {
  return (
    <select
      aria-label={label}
      value=""
      disabled={isDisabled}
      onChange={({ target }) => {
        onPick(target.value)
      }}
    >
      <option value="" disabled>
        {name}
      </option>
      {options.map(({ value, name: optionName }) => (
        <option key={value} value={value}>
          {optionName}
        </option>
      ))}
    </select>
  )
}
