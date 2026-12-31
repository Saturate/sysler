import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { ReactNode } from 'react'
import type { Event } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { calendarColours } from '../look/colours'
import { useLook } from '../look/look'
import { BulkBar } from '../parts/BulkBar'
import { daysBetween, eventLabel, isOnDay, weekdayAndDate } from '../parts/dates'
import { capitalised } from '../parts/describe'
import { Dragging, DropPlace } from '../parts/dragging'
import { MovableTask } from '../parts/MovableTask'
import { moveDue } from '../parts/moveDue'
import { weekFrom } from '../parts/period'
import { QuickAdd } from '../parts/QuickAdd'
import { useSelection } from '../parts/selection'
import { withVariables } from '../parts/style'
import { Turner } from '../parts/Turner'
import { mayEdit, type Save, type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { CalendarPanel } from './CalendarPanel'
import { Page } from './Page'
import { hourOf } from './rail'
import { useEvents } from './useEvents'

interface Props {
  readonly startsOn: string | undefined
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly save: Save
  readonly notices: ReactNode
}

export function WeekScreen({ startsOn, household, state, zone, submit, save, notices }: Props) {
  const { day: today, time } = useClock(zone)
  const { shown } = useLook()
  const selection = useSelection()
  const first = startsOn ?? today
  const period = weekFrom(first, today)
  const last = period.days.at(-1) ?? first
  const { list, isInTrouble } = useEvents(household, state, first, last)
  const tasks = household.days(first, last, zone)
  const late = household.dueOn(today, zone).overdue
  const lateFromBefore = late.filter(({ id }) => !period.days.some((date) => tasks[date]?.due.some((one) => one.id === id)))
  const week = period.days.map((date) => {
    const { weekday, date: dayAndMonth } = weekdayAndDate(date)
    const isToday = date === today
    return {
      date,
      isToday,
      dayAndMonth,
      name: [t`Today`, t`Tomorrow`][daysBetween(today, date)] ?? capitalised(weekday),
      late: isToday ? lateFromBefore : [],
      due: tasks[date]?.due ?? [],
      done: tasks[date]?.done ?? [],
      events: (list?.events ?? []).filter((event) => isOnDay(event, date)),
    }
  })
  const places = week.map(({ date, name }) => ({ value: date, name }))
  const row = { state, zone, submit, selection, isCard: true }

  async function move(id: string, to: string): Promise<void> {
    const task = state.tasks.find((one) => one.id === id)
    if (task === undefined) return
    const shownOn = week.find(({ due }) => due.some((one) => one.id === id))?.date
    if (shownOn !== to) await save(moveDue(task, to, zone, shownOn))
  }

  return (
    <Page
      name="week"
      title={period.title}
      notices={notices}
      aside={
        first === today &&
        list !== undefined &&
        list.calendars.length > 0 && (
          <CalendarPanel list={list} day={today} hourNow={hourOf(time)} mode={shown} />
        )
      }
    >
      <h1 aria-live="polite">{period.title}</h1>
      <Turner screen="week" period={period} today={today} day={first} />
      {isInTrouble && <p><Trans>The calendar could not be read just now.</Trans></p>}
      <BulkBar selection={selection} state={state} zone={zone} submit={submit} />
      <Dragging
        onDrop={(id, { place }) => move(id, place)}
      >
        <div className="days" style={withVariables({ '--n': period.days.length })}>
          {week.map(({ date, isToday, name, dayAndMonth, late, due, done, events }) => (
            <DropPlace key={date} place={date} name={name} className={isToday ? 'day now' : 'day'}>
              <h2>
                {name}
                {late.length + due.length > 0 && (
                  <span className="count" aria-hidden="true">
                    {late.length + due.length}
                  </span>
                )}
                <small>{dayAndMonth}</small>
              </h2>
              <QuickAdd
                household={household}
                state={state}
                projects={state.projects.filter(({ id, archived }) => !archived && mayEdit(state, id))}
                today={today}
                dueWithoutDate={date}
                label={t`Add a task to ${name}`}
                zone={zone}
                submit={submit}
              />
              <ul>
                {events.map((event, position) => (
                  <WeekEvent key={position} event={event} day={date} mode={shown} />
                ))}
                {[...late, ...due].map((task) => (
                  <MovableTask
                    key={task.id}
                    task={task}
                    {...row}
                    day={date}
                    place={due.includes(task) ? date : 'late'}
                    places={places}
                    onMove={(to) => {
                      void move(task.id, to)
                    }}
                  />
                ))}
                {done.map((task) => (
                  <TaskRow key={task.id} task={task} {...row} day={date} />
                ))}
              </ul>
            </DropPlace>
          ))}
        </div>
      </Dragging>
    </Page>
  )
}

function WeekEvent({ event, day, mode }: { readonly event: Event; readonly day: string; readonly mode: 'light' | 'dark' }) {
  const { fill, edge } = calendarColours(event.calendar, mode)
  return (
    <li className="event" style={withVariables({ '--c': fill, '--ce': edge })}>
      <span className="name">{event.is_private ? t`Busy` : (event.title ?? t`No title`)}</span>
      <span className="meta">
        <span>{eventLabel(event, day)}</span>
      </span>
    </li>
  )
}
