import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type SubmitEvent, useCallback, useEffect, useState } from 'react'
import type { CalendarView, Problem } from '../api/schema'
import type { CalendarLinks } from '../device/calendarLinks'
import type { HouseholdState } from '../device/household'
import { Confirm } from '../parts/Confirm'
import { reasonOf } from './reasonOf'

const PROBLEMS: Record<Problem, MessageDescriptor> = {
  link_unreadable: msg`The saved link can no longer be read. Paste it again.`,
  not_public: msg`The calendar asks for a sign-in. Use its secret or shared link.`,
  no_answer: msg`The calendar does not answer.`,
  too_slow: msg`The calendar answers too slowly.`,
  link_not_accepted: msg`The calendar no longer accepts this link.`,
  server_trouble: msg`The calendar has trouble of its own. Sysler keeps trying.`,
  too_many_redirects: msg`The link leads around in circles.`,
  unsafe_redirect: msg`The link leads to an address Sysler does not open.`,
  too_large: msg`The calendar is too large.`,
  not_a_calendar: msg`The link does not lead to a calendar.`,
}
const MAX_NAME = 500

interface Props {
  readonly links: CalendarLinks
  readonly state: HouseholdState
}

export function CalendarSettings({ links, state }: Props) {
  const [calendars, setCalendars] = useState<readonly CalendarView[]>()
  const [trouble, setTrouble] = useState<string>()

  const load = useCallback(
    () =>
      links.all().then(setCalendars, () => {
        setTrouble(t`Your calendars can only be changed with a connection.`)
      }),
    [links],
  )

  useEffect(() => {
    void load()
  }, [load])

  async function add(calendar: Parameters<CalendarLinks['add']>[0]): Promise<boolean> {
    if (/^(https|webcal):\/\//i.test(calendar.link)) return make(links.add(calendar))
    setTrouble(t`The link must start with https:// or webcal://.`)
    return false
  }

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
    <section aria-label={t`Calendars`}>
      <h2 className="apart"><Trans>Calendars</Trans></h2>
      <p><Trans>Sysler shows events from your calendars. It never changes them.</Trans></p>
      {trouble !== undefined && <p role="alert">{trouble}</p>}
      <ul className="rows">
        {calendars?.map(({ name, ...calendar }) => (
          <li key={calendar.id}>
            <span className="grow">
              {name}
              {calendar.problem != null && <small>{i18n._(PROBLEMS[calendar.problem])}</small>}
              {calendar.owner !== state.me?.id && (
                <small>{sharedBy(state.people.get(calendar.owner))}</small>
              )}
            </span>
            {calendar.owner === state.me?.id && (
              <>
                <label className="option">
                  <input
                    type="checkbox"
                    aria-label={t`Share ${name} with everyone`}
                    checked={calendar.shared}
                    onChange={({ target }) => {
                      void make(links.change(calendar.id, { shared: target.checked }))
                    }}
                  />
                  <Trans>Everyone sees it</Trans>
                </label>
                <Confirm
                  label={t`Remove`}
                  name={t`Remove the calendar ${name}`}
                  question={t`Remove ${name}? You need its link to add it again.`}
                  onConfirm={() => {
                    void make(links.remove(calendar.id))
                  }}
                />
              </>
            )}
          </li>
        ))}
      </ul>
      {calendars !== undefined && <AddCalendar onAdd={add} />}
    </section>
  )
}

function sharedBy(owner: string | undefined): string {
  return owner === undefined ? t`Shared by somebody else` : t`Shared by ${owner}`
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
        <Trans>Name</Trans>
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
        <Trans>Private link, ending in .ics</Trans>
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
      <p><Trans>Treat the link like a password. Sysler encrypts it, never shows it again and does not keep it on this device.</Trans></p>
      <label className="option">
        <input
          type="checkbox"
          checked={isShared}
          onChange={({ target }) => {
            setIsShared(target.checked)
          }}
        />
        <Trans>Everyone who uses Sysler here sees its events</Trans>
      </label>
      <button type="submit" className="button" disabled={isAdding || name.trim() === '' || link.trim() === ''}>
        {isAdding ? t`Adding` : t`Add the calendar`}
      </button>
    </form>
  )
}
