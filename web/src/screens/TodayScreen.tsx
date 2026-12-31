import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { ReactNode } from 'react'
import type { EventList, Task } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { calendarColours } from '../look/colours'
import { useLook } from '../look/look'
import { isCalm } from '../parts/calm'
import { BulkBar } from '../parts/BulkBar'
import { clock, isOnDay, weekdayAndDate } from '../parts/dates'
import { capitalised } from '../parts/describe'
import { useSelection } from '../parts/selection'
import { withVariables } from '../parts/style'
import { QuickAdd } from '../parts/QuickAdd'
import { mayEdit, type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { CalendarPanel } from './CalendarPanel'
import { Page } from './Page'
import { addressOf } from './route'
import { hourOf, isAllDay } from './rail'
import { todayLists } from './todayLists'

interface Props {
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly notices: ReactNode
}

export function TodayScreen({ household, state, zone, submit, notices }: Props) {
  const { day, time } = useClock(zone)
  const selection = useSelection()
  const { shown } = useLook()
  const { overdue, today } = todayLists(household.dueOn(day, zone), day)
  const { weekday, date } = weekdayAndDate(day)
  const saved = state.events?.list
  const calendar = saved && { ...saved, events: saved.events.filter((event) => isOnDay(event, day)) }
  const list = (tasks: readonly Task[]) => (
    <ul>
      {tasks.map((task) => (
        <TaskRow key={task.id} task={task} state={state} day={day} zone={zone} submit={submit} selection={selection} />
      ))}
    </ul>
  )

  return (
    <Page
      name="today"
      title={t`Today`}
      notices={notices}
      aside={
        calendar !== undefined &&
        calendar.calendars.length > 0 && (
          <CalendarPanel list={calendar} day={day} hourNow={hourOf(time)} mode={shown} />
        )
      }
    >
      <h1>
        <span className="wk">{capitalised(weekday)}</span> {date}
      </h1>
      {calendar !== undefined && <NextEvent list={calendar} day={day} time={time} mode={shown} />}
      {state.me === undefined ? (
        <p>{state.link === 'checking' ? t`Loading your tasks` : t`Nothing is saved on this device yet.`}</p>
      ) : (
        <>
          <Progress tasks={[...overdue, ...today]} />
          {state.projects.length === 0 && (
            <p>
              <Trans>Tasks live in projects. <a href={addressOf({ screen: 'new-project' })}>Create a project</a></Trans>
            </p>
          )}
          <QuickAdd
            household={household}
            state={state}
            projects={state.projects.filter(({ id, archived }) => !archived && mayEdit(state, id))}
            today={day}
            dueWithoutDate={day}
            zone={zone}
            submit={submit}
          />
          <BulkBar selection={selection} state={state} zone={zone} submit={submit} />
          {overdue.length > 0 && (
            <Section title={t`Overdue`} tasks={overdue}>
              {list(overdue)}
            </Section>
          )}
          <Section title={t`Today`} tasks={today}>
            {today.length > 0 ? list(today) : <p><Trans>Nothing is due today.</Trans></p>}
          </Section>
        </>
      )}
      {state.isCalendarInTrouble && <p><Trans>The calendar could not be read just now.</Trans></p>}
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
      <h2 data-slides={`heading ${title}`}>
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
  const all = tasks.length
  const done = all - openIn(tasks)
  return (
    <div className="bar2" role="img" aria-label={t`${done} of ${all} done`}>
      <i style={{ width: `${(done / all) * 100}%` }} />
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
        document.getElementById('calendar')?.scrollIntoView({ behavior: isCalm() ? 'auto' : 'smooth' })
      }}
    >
      {clock(next.starts.time)} {next.is_private ? t`Busy` : (next.title ?? t`No title`)}
    </button>
  )
}
