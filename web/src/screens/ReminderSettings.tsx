import { useCallback, useEffect, useState } from 'react'
import { RequestRefused } from '../api/client'
import { type Here, NotPermitted, type ReminderChannels, type ReminderChoice } from '../device/reminderChannels'
import { Confirm } from '../parts/Confirm'

const WHY_NOT_HERE: Record<Exclude<Here, 'on' | 'off'>, string> = {
  blocked: 'Notifications from Sysler are blocked in this browser. Allow them in the browser’s settings for this site.',
  needs_home_screen:
    'On an iPhone or iPad, reminders work once Sysler is on the home screen. In Safari, tap Share and then Add to Home Screen. Open Sysler from there, sign in, and turn reminders on.',
  not_possible: 'This browser cannot show reminders from Sysler.',
}

function reasonOf(error: unknown): string {
  if (error instanceof NotPermitted) return 'Reminders stay off here, because notifications were not allowed.'
  if (error instanceof RequestRefused) return `That was not done: ${error.message}.`
  if (error instanceof DOMException) return 'This browser could not reach its notification service. Try again later.'
  return 'That needs a connection. Try again when you are online.'
}

function reachesNobody({ here, others, ntfy }: ReminderChoice): boolean {
  return here !== 'on' && others === 0 && ntfy?.on !== true
}

interface Props {
  readonly reminders: ReminderChannels
}

export function ReminderSettings({ reminders }: Props) {
  const [choice, setChoice] = useState<ReminderChoice>()
  const [trouble, setTrouble] = useState<string>()
  const [isBusy, setIsBusy] = useState(false)

  const load = useCallback(
    () =>
      reminders.read().then(setChoice, () => {
        setTrouble('Where your reminders go can only be changed with a connection.')
      }),
    [reminders],
  )

  useEffect(() => {
    void load()
    return reminders.subscribe(() => void load())
  }, [load, reminders])

  async function make(change: Promise<void>) {
    setTrouble(undefined)
    setIsBusy(true)
    try {
      await change
    } catch (error) {
      setTrouble(reasonOf(error))
    } finally {
      await load()
      setIsBusy(false)
    }
  }

  return (
    <section aria-label="Reminders">
      <h2 className="apart">Reminders</h2>
      {trouble !== undefined && <p role="alert">{trouble}</p>}
      {choice !== undefined && choice.app == null && choice.ntfy == null && (
        <p>This server does not send reminders yet. Whoever runs it has to turn them on.</p>
      )}
      {choice !== undefined && (choice.app != null || choice.ntfy != null) && (
        <>
          {reachesNobody(choice) && <p role="status">No reminders reach you now. Turn on at least one of these.</p>}
          <ul className="rows">
            {choice.app != null && (
              <li>
                <div className="grow">
                  <label className="option">
                    <input
                      type="checkbox"
                      checked={choice.here === 'on'}
                      disabled={isBusy || (choice.here !== 'on' && choice.here !== 'off')}
                      onChange={({ target }) => {
                        void make(target.checked ? reminders.turnOnHere() : reminders.turnOffHere())
                      }}
                    />
                    On this device
                  </label>
                  {choice.here !== 'on' && choice.here !== 'off' && <small>{WHY_NOT_HERE[choice.here]}</small>}
                </div>
              </li>
            )}
            {choice.others > 0 && (
              <li>
                <span className="grow">On {choice.others === 1 ? '1 other device' : `${choice.others} other devices`}</span>
                <Confirm
                  label="Turn off"
                  name="Turn off reminders on other devices"
                  question="Turn reminders off on every other device?"
                  onConfirm={() => {
                    void make(reminders.turnOffElsewhere())
                  }}
                />
              </li>
            )}
            {choice.ntfy != null && (
              <li>
                <div className="grow">
                  <label className="option">
                    <input
                      type="checkbox"
                      checked={choice.ntfy.on}
                      disabled={isBusy}
                      onChange={({ target }) => {
                        void make(reminders.useNtfy(target.checked))
                      }}
                    />
                    In the ntfy app
                  </label>
                  {choice.ntfy.on && (
                    <small>
                      In ntfy, subscribe to the topic <code>{choice.ntfy.topic}</code> on the server{' '}
                      <code>{choice.ntfy.server}</code>. Anyone who knows the topic can read your reminders, so keep it to
                      yourself.
                    </small>
                  )}
                </div>
              </li>
            )}
          </ul>
        </>
      )}
    </section>
  )
}
