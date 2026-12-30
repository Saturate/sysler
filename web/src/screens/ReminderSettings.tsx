import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import { Plural, Trans } from '@lingui/react/macro'
import { useCallback, useEffect, useState } from 'react'
import { type Here, NotPermitted, type ReminderChannels, type ReminderChoice } from '../device/reminderChannels'
import { Confirm } from '../parts/Confirm'
import { reasonOf as usualReasonOf } from './reasonOf'

const WHY_NOT_HERE: Record<Exclude<Here, 'on' | 'off'>, MessageDescriptor> = {
  blocked: msg`Notifications from Sysler are blocked in this browser. Allow them in the browser’s settings for this site.`,
  needs_home_screen:
    msg`On an iPhone or iPad, reminders work once Sysler is on the home screen. In Safari, tap Share and then Add to Home Screen. Open Sysler from there, sign in, and turn reminders on.`,
  not_possible: msg`This browser cannot show reminders from Sysler.`,
}

function reasonOf(error: unknown): string {
  if (error instanceof NotPermitted) return t`Reminders stay off here, because notifications were not allowed.`
  if (error instanceof DOMException) return t`This browser could not reach its notification service. Try again later.`
  return usualReasonOf(error)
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
        setTrouble(t`Where your reminders go can only be changed with a connection.`)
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
    <section aria-label={t`Reminders`}>
      <h2 className="apart"><Trans>Reminders</Trans></h2>
      {trouble !== undefined && <p role="alert">{trouble}</p>}
      {choice !== undefined && choice.app == null && choice.ntfy == null && (
        <p><Trans>This server does not send reminders yet. Whoever runs it has to turn them on.</Trans></p>
      )}
      {choice !== undefined && (choice.app != null || choice.ntfy != null) && (
        <>
          {reachesNobody(choice) && <p role="status"><Trans>No reminders reach you now. Turn on at least one of these.</Trans></p>}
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
                    <Trans>On this device</Trans>
                  </label>
                  {choice.here !== 'on' && choice.here !== 'off' && <small>{i18n._(WHY_NOT_HERE[choice.here])}</small>}
                </div>
              </li>
            )}
            {choice.others > 0 && (
              <li>
                <span className="grow"><Plural value={choice.others} one="On # other device" other="On # other devices" /></span>
                <Confirm
                  label={t`Turn off`}
                  name={t`Turn off reminders on other devices`}
                  question={t`Turn reminders off on every other device?`}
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
                    <Trans>In the ntfy app</Trans>
                  </label>
                  {choice.ntfy.on && <WhereInNtfy topic={choice.ntfy.topic} server={choice.ntfy.server} />}
                </div>
              </li>
            )}
          </ul>
        </>
      )}
    </section>
  )
}

function WhereInNtfy({ topic, server }: { readonly topic: string; readonly server: string }) {
  return (
    <small>
      <Trans>
        In ntfy, subscribe to the topic <code>{topic}</code> on the server <code>{server}</code>. Anyone who knows the
        topic can read your reminders, so keep it to yourself.
      </Trans>
    </small>
  )
}
