import type { ReactNode } from 'react'
import type { Api } from '../api/client'
import type { EventList, Task } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { calendarColours } from '../look/colours'
import { useLook } from '../look/look'
import { clock, weekdayAndDate } from '../parts/dates'
import { withVariables } from '../parts/style'
import { QuickAdd } from '../parts/QuickAdd'
import { mayEdit, type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { CalendarPanel } from './CalendarPanel'
import { Page } from './Page'
import { hourOf, isAllDay } from './rail'
import { todayLists } from './todayLists'
import { useEvents } from './useEvents'

interface Props {
  readonly api: Api
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly notices: ReactNode
}

export function TodayScreen({ api, household, state, zone, submit, notices }: Props) {
  const { day, time } = useClock(zone)
  const events = useEvents(api, day, zone, state.link === 'up_to_date')
  const { shown } = useLook()
  const { overdue, today } = todayLists(household.dueOn(day, zone), day)
  const { weekday, date } = weekdayAndDate(day)
  const calendar = events.kind === 'ready' ? events.list : undefined
  const list = (tasks: readonly Task[]) => (
    <ul>
      {tasks.map((task) => (
        <TaskRow key={task.id} task={task} state={state} day={day} zone={zone} submit={submit} />
      ))}
    </ul>
  )

  return (
    <Page
      name="today"
      title="Today"
      notices={notices}
      aside={
        calendar !== undefined &&
        calendar.calendars.length > 0 && (
          <CalendarPanel list={calendar} day={day} hourNow={hourOf(time)} mode={shown} />
        )
      }
    >
      <h1>
        <span className="wk">{weekday}</span> {date}
      </h1>
      {calendar !== undefined && <NextEvent list={calendar} day={day} time={time} mode={shown} />}
      {state.me === undefined ? (
        <p>{state.link === 'checking' ? 'Loading your tasks' : 'Nothing is saved on this device yet.'}</p>
      ) : (
        <>
          <Progress tasks={[...overdue, ...today]} />
          <QuickAdd
            household={household}
            projects={state.projects.filter(({ id, archived }) => !archived && mayEdit(state, id))}
            day={day}
            zone={zone}
            submit={submit}
          />
          {overdue.length > 0 && (
            <Section title="Overdue" tasks={overdue}>
              {list(overdue)}
            </Section>
          )}
          <Section title="Today" tasks={today}>
            {today.length > 0 ? list(today) : <p>Nothing is due today.</p>}
          </Section>
        </>
      )}
      {events.kind === 'failed' && <p>The calendar could not be loaded.</p>}
    </Page>
  )
}

function openIn(tasks: readonly Task[]): number {
  return tasks.filter(({ status }) => status.state === 'open').length
}

interface SectionProps {
  readonly title: string
  readonly tasks: readonly Task[]
  readonly children: ReactNode
}

function Section({ title, tasks, children }: SectionProps) {
  const open = openIn(tasks)
  return (
    <section aria-label={title}>
      <h2>
        {title}
        {open > 0 && (
          <span className="count" aria-hidden="true">
            {open}
          </span>
        )}
      </h2>
      {children}
    </section>
  )
}

function Progress({ tasks }: { readonly tasks: readonly Task[] }) {
  if (tasks.length === 0) return null
  const done = tasks.length - openIn(tasks)
  return (
    <div className="bar2" role="img" aria-label={`${done} of ${tasks.length} done`}>
      <i style={{ width: `${(done / tasks.length) * 100}%` }} />
    </div>
  )
}

interface NextEventProps {
  readonly list: EventList
  readonly day: string
  readonly time: string
  readonly mode: 'light' | 'dark'
}

function NextEvent({ list, day, time, mode }: NextEventProps) {
  const next = list.events.find(
    (event) => !isAllDay(event, day) && event.starts.date === day && (event.starts.time ?? '') > time,
  )
  if (next?.starts.time == null) return null
  const { fill, edge } = calendarColours(next.calendar, mode)
  return (
    <button
      type="button"
      className="next"
      style={withVariables({ '--c': fill, '--ce': edge })}
      onClick={() => {
        const isCalm = matchMedia('(prefers-reduced-motion: reduce)').matches
        document.getElementById('calendar')?.scrollIntoView({ behavior: isCalm ? 'auto' : 'smooth' })
      }}
    >
      {clock(next.starts.time)} {next.is_private ? 'Busy' : (next.title ?? 'No title')}
    </button>
  )
}
