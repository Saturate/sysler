import type { ReactNode } from 'react'
import type { Event } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { calendarColours } from '../look/colours'
import { useLook } from '../look/look'
import { BulkBar } from '../parts/BulkBar'
import { addDays, eventLabel, isOnDay, weekdayAndDate } from '../parts/dates'
import { Dragging, DropPlace } from '../parts/dragging'
import { MovableTask } from '../parts/MovableTask'
import { moveDue } from '../parts/moveDue'
import { QuickAdd } from '../parts/QuickAdd'
import { useSelection } from '../parts/selection'
import { withVariables } from '../parts/style'
import { mayEdit, type Save, type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { CalendarPanel } from './CalendarPanel'
import { Page } from './Page'
import { hourOf } from './rail'

const DAYS = [0, 1, 2, 3, 4, 5, 6]

interface Props {
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly save: Save
  readonly notices: ReactNode
}

export function WeekScreen({ household, state, zone, submit, save, notices }: Props) {
  const { day: today, time } = useClock(zone)
  const { shown } = useLook()
  const selection = useSelection()
  const now = household.dueOn(today, zone)
  const week = DAYS.map((offset) => {
    const date = addDays(today, offset)
    const isToday = offset === 0
    const { weekday, date: dayAndMonth } = weekdayAndDate(date)
    return {
      date,
      isToday,
      dayAndMonth,
      name: ['Today', 'Tomorrow'][offset] ?? weekday,
      late: isToday ? now.overdue : [],
      due: isToday ? now.due : household.dueOn(date, zone).due,
      done: isToday ? now.done : [],
      events: (state.events?.list.events ?? []).filter((event) => isOnDay(event, date)),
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
      title="This week"
      notices={notices}
      aside={
        state.events !== undefined &&
        state.events.list.calendars.length > 0 && (
          <CalendarPanel list={state.events.list} day={today} hourNow={hourOf(time)} mode={shown} />
        )
      }
    >
      <h1>This week</h1>
      {state.isCalendarInTrouble && <p>The calendar could not be read just now.</p>}
      <BulkBar selection={selection} state={state} zone={zone} submit={submit} />
      <Dragging
        onDrop={(id, { place }) => move(id, place)}
      >
        <div className="days" style={withVariables({ '--n': DAYS.length })}>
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
                projects={state.projects.filter(({ id, archived }) => !archived && mayEdit(state, id))}
                today={today}
                dueWithoutDate={date}
                label={`Add a task to ${name}`}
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
      <span className="name">{event.is_private ? 'Busy' : (event.title ?? 'No title')}</span>
      <span className="meta">
        <span>{eventLabel(event.starts, event.ends, day)}</span>
      </span>
    </li>
  )
}
