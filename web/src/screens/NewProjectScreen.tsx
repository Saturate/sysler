import type { ReactNode } from 'react'
import type { Action } from '../api/schema'
import { AddLine } from '../parts/AddLine'
import type { Submit } from '../parts/TaskRow'
import { Page } from './Page'
import { ranksBetween } from './placing'
import { go } from './route'

const COLUMNS = ['To do', 'Doing', 'Done']

interface Props {
  readonly submit: Submit
  readonly notices: ReactNode
}

function newProject(project: string, name: string): readonly Action[] {
  const ranks = ranksBetween(COLUMNS.length) ?? []
  const columns = COLUMNS.map((column, index) => ({ id: crypto.randomUUID(), name: column, rank: ranks[index] ?? '' }))
  return [
    { type: 'create_project', project, name },
    ...columns.map(({ id, ...column }): Action => ({ type: 'add_column', project, column: id, ...column })),
    { type: 'set_done_column', project, column: { seen: null, to: columns.at(-1)?.id ?? null } },
  ]
}

export function NewProjectScreen({ submit, notices }: Props) {
  return (
    <Page name="settings" title="New project" notices={notices}>
      <h1>New project</h1>
      <p>Only you can see it until you add somebody. You can change its columns, labels and people next.</p>
      <AddLine
        label="Name of the project"
        onAdd={(name) => {
          const project = crypto.randomUUID()
          submit(...newProject(project, name))
          go({ screen: 'project', project })
        }}
      />
    </Page>
  )
}
