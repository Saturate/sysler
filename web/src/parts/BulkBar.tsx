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
        Select several
      </button>
    )
  }

  function change(change: (task: Task) => Action | undefined) {
    const actions = tasks.map(change).filter((action) => action !== undefined)
    if (actions.length > 0) submit(...actions)
    selection.stop()
  }

  return (
    <div className="bulk" role="group" aria-label="Change the selected tasks">
      <strong role="status">{tasks.length === 1 ? '1 task selected' : `${tasks.length} tasks selected`}</strong>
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
        Done
      </button>
      <span className="pair">
        <input
          type="date"
          aria-label="New date for the selected tasks"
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
            Move to this date
          </button>
        )}
      </span>
      {onColumn !== undefined && columns.length > 0 && (
        <Pick
          name="Move to column"
          options={columns.map(({ id, name }) => ({ value: id, name }))}
          isDisabled={isEmpty}
          onPick={(column) => {
            onColumn(tasks, column)
            selection.stop()
          }}
        />
      )}
      <Pick
        name="Move to project"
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
          name="Change label"
          options={Object.entries(labels).flatMap(([label, name]) => [
            { value: `on ${label}`, name: `Add ${name}` },
            { value: `off ${label}`, name: `Remove ${name}` },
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
        Move to the trash
      </button>
      <button type="button" className="button" onClick={selection.stop}>
        Cancel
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
