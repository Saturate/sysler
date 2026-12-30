import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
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
    <Page name="settings" title={t`Trash`} notices={notices}>
      <h1><Trans>Trash</Trans></h1>
      <p>{newestFirst.length === 0 ? t`The trash is empty.` : t`Tasks stay here for 30 days.`}</p>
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
                aria-label={t`Put back ${task.title}`}
                onClick={() => {
                  submit({ type: 'restore_task', task: task.id })
                }}
              >
                <Trans>Put back</Trans>
              </button>
            )}
          </li>
        ))}
      </ul>
    </Page>
  )
}
