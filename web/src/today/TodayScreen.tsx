import type { ReactNode } from 'react'
import type { Api } from '../api/client'
import type { Event, EventList, Task } from '../api/schema'
import { dueLabel, eventLabel, longDate } from './dates'
import { type Names, useToday } from './useToday'

interface Props {
  readonly api: Api
  readonly zone: string
  readonly onSignInAgain: () => void
}

export function TodayScreen({ api, zone, onSignInAgain }: Props) {
  const { state, retry } = useToday(api, zone)
  switch (state.kind) {
    case 'loading':
      return <p role="status">Loading today</p>
    case 'signed_out':
      return (
        <Trouble says="Your sign-in has run out." fix="Sign in again" onFix={onSignInAgain} />
      )
    case 'not_allowed':
      return (
        <Trouble
          says="Sysler was not allowed to read your tasks. Sign in again and allow sysler:read."
          fix="Sign in again"
          onFix={onSignInAgain}
        />
      )
    case 'failed':
      return (
        <Trouble says="Sysler could not be reached. Check your connection." fix="Try again" onFix={retry} />
      )
    case 'ready': {
      const { date, overdue, due, calendar_events } = state.today
      const about = { today: date, zone, names: state.names }
      return (
        <>
          <h1>{longDate(date)}</h1>
          {overdue.length > 0 && (
            <Section title="Overdue">
              <TaskList tasks={overdue} {...about} />
            </Section>
          )}
          <Section title="Today">
            {due.length > 0 ? <TaskList tasks={due} {...about} /> : <p>Nothing is due today.</p>}
          </Section>
          {calendar_events != null && <Calendar list={calendar_events} today={date} />}
        </>
      )
    }
  }
}

interface TroubleProps {
  readonly says: string
  readonly fix: string
  readonly onFix: () => void
}

function Trouble({ says, fix, onFix }: TroubleProps) {
  return (
    <div role="alert">
      <p>{says}</p>
      <button type="button" onClick={onFix}>
        {fix}
      </button>
    </div>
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

interface TaskListProps {
  readonly tasks: readonly Task[]
  readonly today: string
  readonly zone: string
  readonly names: Names
}

function TaskList({ tasks, today, zone, names }: TaskListProps) {
  return (
    <ul>
      {tasks.map((task) => {
        const people = task.assignees.map((id) => names.people.get(id) ?? 'someone')
        const where = names.projects.get(task.project)
        const details = [
          ...(where === undefined ? [] : [where]),
          ...(people.length > 0 ? [`for ${people.join(' and ')}`] : []),
        ]
        return (
          <li key={task.id}>
            <span className="title">{task.title}</span>
            {task.due != null && <span className="when">{dueLabel(task.due, today, zone)}</span>}
            <span className="details">{details.join(', ')}</span>
          </li>
        )
      })}
    </ul>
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
