import type { ReactNode } from 'react'
import type { Api } from '../api/client'
import type { Event, EventList, Task } from '../api/schema'
import { DeviceStatus } from '../device/DeviceStatus'
import type { Household } from '../device/household'
import { useHousehold } from '../device/useHousehold'
import { dueLabel, eventLabel, longDate } from './dates'
import { useDay } from './useDay'
import { useEvents } from './useEvents'

interface Props {
  readonly api: Api
  readonly household: Household
  readonly zone: string
  readonly onSignInAgain: () => void
}

export function TodayScreen({ api, household, zone, onSignInAgain }: Props) {
  const state = useHousehold(household)
  const day = useDay(zone)
  const events = useEvents(api, day, zone, state.link === 'up_to_date')
  const { overdue, due } = household.dueOn(day, zone)
  const projects = new Map(state.projects.map(({ id, name }) => [id, name]))
  const list = (tasks: readonly Task[]) => (
    <ul>
      {tasks.map((task) => (
        <TaskRow
          key={task.id}
          task={task}
          when={task.due == null ? '' : dueLabel(task.due, day, zone)}
          project={projects.get(task.project)}
          people={task.assignees.map((id) => state.people.get(id) ?? 'someone')}
          onDone={() =>
            void household.submit({ type: 'complete_task', task: task.id, completed_at: new Date().toISOString() })
          }
        />
      ))}
    </ul>
  )

  return (
    <>
      <DeviceStatus household={household} state={state} onSignInAgain={onSignInAgain} />
      <h1>{longDate(day)}</h1>
      {state.me === undefined ? (
        <p>{state.link === 'checking' ? 'Loading your tasks' : 'Nothing is saved on this device yet.'}</p>
      ) : (
        <>
          {overdue.length > 0 && <Section title="Overdue">{list(overdue)}</Section>}
          <Section title="Today">{due.length > 0 ? list(due) : <p>Nothing is due today.</p>}</Section>
        </>
      )}
      {events.kind === 'failed' && <p>The calendar could not be loaded.</p>}
      {events.kind === 'ready' && events.list !== undefined && <Calendar list={events.list} today={day} />}
    </>
  )
}

function Section({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <section aria-label={title}>
      <h2>{title}</h2>
      {children}
    </section>
  )
}

interface TaskRowProps {
  readonly task: Task
  readonly when: string
  readonly project: string | undefined
  readonly people: readonly string[]
  readonly onDone: () => void
}

function TaskRow({ task, when, project, people, onDone }: TaskRowProps) {
  const details = [
    ...(project === undefined ? [] : [project]),
    ...(people.length > 0 ? [`for ${people.join(' and ')}`] : []),
  ]
  return (
    <li>
      <label className="title">
        <input type="checkbox" checked={false} onChange={onDone} />
        {task.title}
      </label>
      <span className="when">{when}</span>
      <span className="details">{details.join(', ')}</span>
    </li>
  )
}

function Calendar({ list, today }: { readonly list: EventList; readonly today: string }) {
  if (list.calendars.length === 0) return null
  const calendars = new Map(list.calendars.map(({ id, name }) => [id, name]))
  const troubled = list.calendars.filter(({ id, problem }) => problem != null || list.incomplete.includes(id))
  return (
    <Section title="In the calendar">
      {list.events.length === 0 && <p>No events today.</p>}
      <ul>
        {list.events.map((event) => (
          <li key={keyOf(event)}>
            <span className="title">{event.is_private ? 'Busy' : (event.title ?? 'No title')}</span>
            <span className="when">{eventLabel(event.starts, event.ends, today)}</span>
            <span className="details">{calendars.get(event.calendar)}</span>
          </li>
        ))}
      </ul>
      {troubled.map(({ id, name }) => (
        <p key={id}>{name} may be missing events, because it could not be read completely.</p>
      ))}
    </Section>
  )
}

function keyOf({ calendar, starts, ends, title }: Event): string {
  return JSON.stringify([calendar, starts, ends, title])
}
