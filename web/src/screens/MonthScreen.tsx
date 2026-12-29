import type { ReactNode } from 'react'
import type { Event, Task } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { calendarColours, dotColour } from '../look/colours'
import { useLook } from '../look/look'
import { clock, eventLabel, isOnDay, longDate } from '../parts/dates'
import { Dragging, DropPlace, Handle, useMovable } from '../parts/dragging'
import { moveDue } from '../parts/moveDue'
import { monthOf } from '../parts/period'
import { QuickAdd } from '../parts/QuickAdd'
import { useSelection } from '../parts/selection'
import { withVariables } from '../parts/style'
import { mayEdit, type Save, type Submit, TaskRow } from '../parts/TaskRow'
import { Turner } from '../parts/Turner'
import { useClock } from '../parts/useClock'
import { Page } from './Page'
import { addressOf } from './route'
import { useEvents } from './useEvents'

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']

interface Props {
  readonly picked: string | undefined
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly save: Save
  readonly notices: ReactNode
}

export function MonthScreen({ picked, household, state, zone, submit, save, notices }: Props) {
  const { day: today } = useClock(zone)
  const { shown: mode } = useLook()
  const selection = useSelection()
  const day = picked ?? today
  const period = monthOf(day)
  const [first = day, last = day] = [period.days[0], period.days.at(-1)]
  const { list, isInTrouble } = useEvents(household, state, first, last)
  const tasks = household.days(first, last, zone)
  const month = period.days.map((date) => ({
    date,
    isOutside: date.slice(0, 7) !== day.slice(0, 7),
    due: tasks[date]?.due ?? [],
    done: tasks[date]?.done ?? [],
    events: (list?.events ?? []).filter((event) => isOnDay(event, date)),
  }))
  const open = month.find(({ date }) => date === day)
  const row = { state, zone, submit, selection, day }

  async function move(id: string, to: string): Promise<void> {
    const from = month.find(({ due }) => due.some((one) => one.id === id))
    const task = from?.due.find((one) => one.id === id)
    if (from !== undefined && task !== undefined && from.date !== to) await save(moveDue(task, to, zone, from.date))
  }

  return (
    <Page name="month" title={period.title} notices={notices}>
      <h1 aria-live="polite">{period.title}</h1>
      <Turner screen="month" period={period} today={today} day={day} />
      {isInTrouble && <p>The calendar could not be read just now.</p>}
      <Dragging onDrop={(id, { place }) => move(id, place)}>
        <div className="weekdays" aria-hidden="true">
          {WEEKDAYS.map((name) => (
            <span key={name}>{name}</span>
          ))}
        </div>
        <div className="cells">
          {month.map(({ date, isOutside, due, done, events }) => (
            <DropPlace
              key={date}
              place={date}
              name={longDate(date)}
              className={`cell ${isOutside ? 'outside' : ''} ${date === today ? 'now' : ''} ${date === day ? 'picked' : ''}`}
            >
              <DayLink date={date} isPicked={date === day} />
              <ul>
                {events.map((event, position) => (
                  <MonthEvent key={position} event={event} day={date} mode={mode} />
                ))}
                {due.map((task) =>
                  mayEdit(state, task.project) ? (
                    <MovableEntry key={task.id} task={task} place={date} />
                  ) : (
                    <li key={task.id} className="entry">
                      <Entry task={task} />
                    </li>
                  ),
                )}
                {done.map((task) => (
                  <li key={task.id} className="entry done">
                    <Entry task={task} />
                  </li>
                ))}
              </ul>
              <span className="marks" aria-hidden="true">
                {events.length > 0 && <i className="mark event" />}
                {due.length > 0 && <i className="mark" />}
              </span>
            </DropPlace>
          ))}
        </div>
      </Dragging>
      {open !== undefined && (
        <section className="opened" aria-label="The day you picked">
          <h2>{longDate(day)}</h2>
          <QuickAdd
            household={household}
            projects={state.projects.filter(({ id, archived }) => !archived && mayEdit(state, id))}
            today={today}
            dueWithoutDate={day}
            label={`Add a task to ${longDate(day)}`}
            zone={zone}
            submit={submit}
          />
          <ul>
            {open.events.map((event, position) => (
              <MonthEvent key={position} event={event} day={day} mode={mode} />
            ))}
            {[...open.due, ...open.done].map((task) => (
              <TaskRow key={task.id} task={task} {...row} />
            ))}
          </ul>
          {open.events.length + open.due.length + open.done.length === 0 && <p>Nothing on this day.</p>}
        </section>
      )}
    </Page>
  )
}

function DayLink({ date, isPicked }: { readonly date: string; readonly isPicked: boolean }) {
  const number = Number(date.slice(8))
  return (
    <>
      <a className="number wide" href={addressOf({ screen: 'week', day: date })} aria-label={`The week from ${longDate(date)}`}>
        {number}
      </a>
      <a
        className="number narrow"
        href={addressOf({ screen: 'month', day: date })}
        aria-label={longDate(date)}
        aria-current={isPicked ? 'date' : undefined}
      >
        {number}
      </a>
    </>
  )
}

function Entry({ task }: { readonly task: Task }) {
  return (
    <>
      <i className="dot" style={withVariables({ '--d': dotColour(task.project) })} />
      <a draggable={false} href={addressOf({ screen: 'task', task: task.id })}>
        {task.due?.time != null && <small>{clock(task.due.time)} </small>}
        {task.title}
      </a>
    </>
  )
}

function MovableEntry({ task, place }: { readonly task: Task; readonly place: string }) {
  const { ref, handleRef, className, style } = useMovable({ kind: 'card', id: task.id, name: task.title, place, index: undefined })
  return (
    <li ref={ref} className={`entry ${className}`} style={style} data-slides={task.id} data-lands="">
      <Entry task={task} />
      <Handle handleRef={handleRef} label={`Drag ${task.title}`} />
    </li>
  )
}

function MonthEvent({ event, day, mode }: { readonly event: Event; readonly day: string; readonly mode: 'light' | 'dark' }) {
  const { fill, edge } = calendarColours(event.calendar, mode)
  const label = eventLabel(event.starts, event.ends, day)
  return (
    <li className="event" style={withVariables({ '--c': fill, '--ce': edge })}>
      {label !== 'All day' && <small>{label.split(' to ')[0]} </small>}
      {event.is_private ? 'Busy' : (event.title ?? 'No title')}
    </li>
  )
}
