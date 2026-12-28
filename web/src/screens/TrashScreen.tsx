import type { ReactNode } from 'react'
import type { HouseholdState } from '../device/household'
import { mayEdit, type Submit } from '../parts/TaskRow'
import { Page } from './Page'

interface Props {
  readonly state: HouseholdState
  readonly submit: Submit
  readonly notices: ReactNode
}

export function TrashScreen({ state, submit, notices }: Props) {
  const newestFirst = state.trash.toSorted((one, other) =>
    (other.trashed_at ?? '').localeCompare(one.trashed_at ?? ''),
  )
  return (
    <Page name="settings" title="Trash" notices={notices}>
      <h1>Trash</h1>
      <p>{newestFirst.length === 0 ? 'The trash is empty.' : 'Tasks stay here for 30 days.'}</p>
      <ul className="rows">
        {newestFirst.map((task) => (
          <li key={task.id}>
            <span className="grow">
              {task.title}
              <small>{state.projects.find(({ id }) => id === task.project)?.name}</small>
            </span>
            {mayEdit(state, task.project) && (
              <button
                type="button"
                className="button"
                aria-label={`Put back ${task.title}`}
                onClick={() => {
                  submit({ type: 'restore_task', task: task.id })
                }}
              >
                Put back
              </button>
            )}
          </li>
        ))}
      </ul>
    </Page>
  )
}
