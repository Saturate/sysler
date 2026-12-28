import { useEffect, useState, useSyncExternalStore } from 'react'
import type { ReminderChannels } from './reminderChannels'

export function useRenewedReminders(reminders: ReminderChannels, isSignedIn: boolean): void {
  useEffect(() => {
    if (isSignedIn) reminders.renewHere().catch(() => undefined)
  }, [reminders, isSignedIn])
}

interface Props {
  readonly reminders: ReminderChannels
}

export function RemindersStopped({ reminders }: Props) {
  const hasStopped = useSyncExternalStore(reminders.subscribe, reminders.hasStoppedHere)
  const [hasFailed, setHasFailed] = useState(false)
  if (!hasStopped) return undefined
  const choose = (choice: Promise<void>) => {
    setHasFailed(false)
    choice.catch(() => {
      setHasFailed(true)
    })
  }
  return (
    <div role="alert" className="notice">
      <p>
        This device no longer gets reminders.
        {hasFailed && ' That did not work now. Settings says more.'}
      </p>
      <button
        type="button"
        className="button"
        onClick={() => {
          choose(reminders.turnOnHere())
        }}
      >
        Turn them on again
      </button>
      <button
        type="button"
        className="button"
        onClick={() => {
          choose(reminders.turnOffHere())
        }}
      >
        Leave them off
      </button>
    </div>
  )
}
