import { type ReactNode, useState } from 'react'
import type { Household, HouseholdState } from '../device/household'
import { NOTHING_TO_SELECT } from '../parts/selection'
import { type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { Page } from './Page'

const SHOWN = 50

interface Props {
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly notices: ReactNode
}

export function SearchScreen({ household, state, zone, submit, notices }: Props) {
  const { day } = useClock(zone)
  const [text, setText] = useState('')
  const found = household.search(text)
  return (
    <Page name="settings" title="Search" notices={notices}>
      <h1>Search</h1>
      <input
        type="search"
        className="add"
        aria-label="Search all tasks"
        placeholder="Search titles, notes, checklists and labels"
        autoComplete="off"
        autoFocus
        value={text}
        onChange={({ target }) => {
          setText(target.value)
        }}
      />
      <p role="status">{text.trim() === '' ? '' : countOf(found.length)}</p>
      <ul>
        {found.slice(0, SHOWN).map((task) => (
          <TaskRow
            key={task.id}
            task={task}
            state={state}
            day={day}
            zone={zone}
            submit={submit}
            selection={NOTHING_TO_SELECT}
          />
        ))}
      </ul>
    </Page>
  )
}

function countOf(found: number): string {
  if (found === 0) return 'Nothing found.'
  if (found > SHOWN) return `The first ${SHOWN} of ${found} tasks. Add a word to narrow it down.`
  return found === 1 ? '1 task' : `${found} tasks`
}
