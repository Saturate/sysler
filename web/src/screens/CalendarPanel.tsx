import type { EventList } from '../api/schema'
import { calendarColours } from '../look/colours'
import { eventLabel, isOnDay } from '../parts/dates'
import { withVariables } from '../parts/style'
import { isAllDay, placeOnRail } from './rail'

interface Props {
  readonly list: EventList
  readonly day: string
  readonly hourNow: number
  readonly mode: 'light' | 'dark'
}

function heightOf(hours: number): string {
  if (hours < 1) return 'short'
  return hours < 1.5 ? 'tight' : ''
}

export function CalendarPanel({ list: everything, day, hourNow, mode }: Props) {
  const list = { ...everything, events: everything.events.filter((event) => isOnDay(event, day)) }
  const names = new Map(list.calendars.map(({ id, name }) => [id, name]))
  const troubled = list.calendars.filter(({ id, problem }) => problem != null || list.incomplete.includes(id))
  const { start, placed } = placeOnRail(list.events, day)
  const allDay = list.events.filter((event) => isAllDay(event, day))
  const hours = Array.from({ length: 24 }, (_, hour) => hour).filter((hour) => hour > start && hour % 2 === 0)
  const tint = (calendar: string) => {
    const { fill, edge } = calendarColours(calendar, mode)
    return { '--c': fill, '--ce': edge }
  }
  return (
    <aside className="cal" id="calendar" aria-label="Calendar">
      <div className="inner" style={withVariables({ '--now': hourNow, '--start': start })}>
        <h2>In the calendar</h2>
        <div className="hours" aria-hidden="true">
          {hours.map((hour) => (
            <span key={hour} style={withVariables({ '--h': hour })}>{`${String(hour).padStart(2, '0')}:00`}</span>
          ))}
        </div>
        {allDay.length > 0 && (
          <ul className="allday">
            {allDay.map((event, position) => (
              <li key={position} style={withVariables(tint(event.calendar))}>
                <span>All day</span>
                <span className="what">{event.is_private ? 'Busy' : (event.title ?? 'No title')}</span>
              </li>
            ))}
          </ul>
        )}
        <ul className="timed">
          {placed.map(({ event, from, to, lane, lanes }, position) => (
            <li
              key={position}
              className={heightOf(to - from)}
              style={withVariables({ '--from': from, '--to': to, '--lane': lane, '--lanes': lanes, ...tint(event.calendar) })}
            >
              <span>{eventLabel(event.starts, event.ends, day).split(' to ')[0]}</span>
              <span>
                <span className="what">{event.is_private ? 'Busy' : (event.title ?? 'No title')}</span>
                <span className="cname">
                  <br />
                  {event.ends.date === day && event.ends.time != null && `until ${event.ends.time.slice(0, 5)}, `}
                  {names.get(event.calendar)}
                </span>
              </span>
            </li>
          ))}
        </ul>
        {list.events.length === 0 && <p>No events today.</p>}
        {troubled.map(({ id, name }) => (
          <p key={id} className="trouble">
            {name} may be missing events, because it could not be read completely.
          </p>
        ))}
        {hourNow >= start && <div className="nowline" />}
      </div>
    </aside>
  )
}
