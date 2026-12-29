import { type SubmitEvent, useCallback, useEffect, useState } from 'react'
import { RequestRefused } from '../api/client'
import type { CalendarView, Problem } from '../api/schema'
import type { CalendarLinks } from '../device/calendarLinks'
import type { HouseholdState } from '../device/household'
import { Confirm } from '../parts/Confirm'

const PROBLEMS: Record<Problem, string> = {
  link_unreadable: 'The saved link can no longer be read. Paste it again.',
  not_public: 'The calendar asks for a sign-in. Use its secret or shared link.',
  no_answer: 'The calendar does not answer.',
  too_slow: 'The calendar answers too slowly.',
  link_not_accepted: 'The calendar no longer accepts this link.',
  server_trouble: 'The calendar has trouble of its own. Sysler keeps trying.',
  too_many_redirects: 'The link leads around in circles.',
  unsafe_redirect: 'The link leads to an address Sysler does not open.',
  too_large: 'The calendar is too large.',
  not_a_calendar: 'The link does not lead to a calendar.',
}
const MAX_NAME = 500

interface Props {
  readonly links: CalendarLinks
  readonly state: HouseholdState
}

function reasonOf(error: unknown): string {
  if (error instanceof RequestRefused) return `That was not done: ${error.message}.`
  return 'That needs a connection. Try again when you are online.'
}

export function CalendarSettings({ links, state }: Props) {
  const [calendars, setCalendars] = useState<readonly CalendarView[]>()
  const [trouble, setTrouble] = useState<string>()

  const load = useCallback(
    () =>
      links.all().then(setCalendars, () => {
        setTrouble('Your calendars can only be changed with a connection.')
      }),
    [links],
  )

  useEffect(() => {
    void load()
  }, [load])

  async function make(change: Promise<void>): Promise<boolean> {
    setTrouble(undefined)
    try {
      await change
      return true
    } catch (error) {
      setTrouble(reasonOf(error))
      return false
    } finally {
      await load()
    }
  }

  return (
    <section aria-label="Calendars">
      <h2 className="apart">Calendars</h2>
      <p>Sysler shows events from your calendars. It never changes them.</p>
      {trouble !== undefined && <p role="alert">{trouble}</p>}
      <ul className="rows">
        {calendars?.map((calendar) => (
          <li key={calendar.id}>
            <span className="grow">
              {calendar.name}
              {calendar.problem != null && <small>{PROBLEMS[calendar.problem]}</small>}
              {calendar.owner !== state.me?.id && (
                <small>Shared by {state.people.get(calendar.owner) ?? 'somebody else'}</small>
              )}
            </span>
            {calendar.owner === state.me?.id && (
              <>
                <label className="option">
                  <input
                    type="checkbox"
                    aria-label={`Share ${calendar.name} with everyone`}
                    checked={calendar.shared}
                    onChange={({ target }) => {
                      void make(links.change(calendar.id, { shared: target.checked }))
                    }}
                  />
                  Everyone sees it
                </label>
                <Confirm
                  label="Remove"
                  name={`Remove the calendar ${calendar.name}`}
                  question={`Remove ${calendar.name}? You need its link to add it again.`}
                  onConfirm={() => {
                    void make(links.remove(calendar.id))
                  }}
                />
              </>
            )}
          </li>
        ))}
      </ul>
      {calendars !== undefined && <AddCalendar onAdd={(calendar) => make(links.add(calendar))} />}
    </section>
  )
}

interface AddProps {
  readonly onAdd: (calendar: { id: string; name: string; link: string; shared: boolean }) => Promise<boolean>
}

function AddCalendar({ onAdd }: AddProps) {
  const [id, setId] = useState(() => crypto.randomUUID())
  const [name, setName] = useState('')
  const [link, setLink] = useState('')
  const [isShared, setIsShared] = useState(false)
  const [isAdding, setIsAdding] = useState(false)

  async function add(event: SubmitEvent) {
    event.preventDefault()
    setIsAdding(true)
    const isAdded = await onAdd({ id, name: name.trim(), link: link.trim(), shared: isShared })
    setIsAdding(false)
    if (!isAdded) return
    setId(crypto.randomUUID())
    setName('')
    setLink('')
    setIsShared(false)
  }

  return (
    <form className="stack" autoComplete="off" onSubmit={(event) => void add(event)}>
      <label className="setting">
        Name
        <input
          value={name}
          maxLength={MAX_NAME}
          autoComplete="off"
          onChange={({ target }) => {
            setName(target.value)
          }}
        />
      </label>
      <label className="setting">
        Private link, ending in .ics
        <input
          value={link}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          onChange={({ target }) => {
            setLink(target.value)
          }}
        />
      </label>
      <p>Treat the link like a password. Sysler encrypts it, never shows it again and does not keep it on this device.</p>
      <label className="option">
        <input
          type="checkbox"
          checked={isShared}
          onChange={({ target }) => {
            setIsShared(target.checked)
          }}
        />
        Everyone who uses Sysler here sees its events
      </label>
      <button type="submit" className="button" disabled={isAdding || name.trim() === '' || link.trim() === ''}>
        {isAdding ? 'Adding' : 'Add the calendar'}
      </button>
    </form>
  )
}
