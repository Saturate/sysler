import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type SubmitEvent, useCallback, useEffect, useState } from 'react'
import type { AppPasswordView, MadeAppPassword } from '../api/schema'
import type { AppPasswords } from '../device/appPasswords'
import { Confirm } from '../parts/Confirm'
import { shortDate } from '../parts/dates'
import { reasonOf } from './reasonOf'

const MAX_NAME = 500
const ADDRESS = '/dav/'

interface Props {
  readonly appPasswords: AppPasswords
}

export function CalendarAppSettings({ appPasswords }: Props) {
  const [apps, setApps] = useState<readonly AppPasswordView[]>()
  const [made, setMade] = useState<MadeAppPassword>()
  const [trouble, setTrouble] = useState<string>()

  const load = useCallback(
    () =>
      appPasswords.all().then(setApps, () => {
        setTrouble(t`Calendar apps can only be changed with a connection.`)
      }),
    [appPasswords],
  )

  useEffect(() => {
    void load()
  }, [load])

  async function attempt(change: () => Promise<void>): Promise<boolean> {
    setTrouble(undefined)
    try {
      await change()
      return true
    } catch (error) {
      setTrouble(reasonOf(error))
      return false
    } finally {
      await load()
    }
  }

  return (
    <section aria-label={t`Calendar apps`}>
      <h2 className="apart"><Trans>Your tasks in a calendar app</Trans></h2>
      <p>
        <Trans>See tasks with a date in Fastmail, Apple Calendar or another app that supports CalDAV. Each project is a
        calendar. The app can show your tasks, but not change them.</Trans>
      </p>
      {trouble !== undefined && <p role="alert">{trouble}</p>}
      <ul className="rows">
        {apps?.map(({ id, name, last_used_on: lastUsed }) => (
          <li key={id}>
            <span className="grow">
              {name}
              <small>{lastUse(lastUsed)}</small>
            </span>
            <Confirm
              label={t`Remove`}
              name={t`Remove the app ${name}`}
              question={t`Remove ${name}? It stops showing your tasks.`}
              onConfirm={() => {
                if (made?.id === id) setMade(undefined)
                void attempt(() => appPasswords.remove(id))
              }}
            />
          </li>
        ))}
      </ul>
      {made !== undefined && (
        <HowToConnect
          made={made}
          onDone={() => {
            setMade(undefined)
          }}
        />
      )}
      {apps !== undefined && made === undefined && (
        <AddApp
          onAdd={(name) =>
            attempt(async () => {
              setMade(await appPasswords.make({ id: crypto.randomUUID(), name }))
            })
          }
        />
      )}
    </section>
  )
}

function lastUse(day: string | null | undefined): string {
  if (day == null) return t`Not used yet`
  const date = shortDate(day)
  return t`Last used ${date}`
}

function HowToConnect({ made, onDone }: { readonly made: MadeAppPassword; readonly onDone: () => void }) {
  const { name } = made
  return (
    <div className="stack" role="group" aria-label={t`Connect ${name}`}>
      <p><Trans>Add a CalDAV account in {name} with these three. The password is shown only now.</Trans></p>
      <ul className="rows">
        <ToCopy label={t`Address`} value={new URL(ADDRESS, location.origin).href} />
        <ToCopy label={t`Username`} value={made.username} />
        <ToCopy label={t`Password`} value={made.password} />
      </ul>
      <button type="button" className="button" onClick={onDone}>
        <Trans>I have added it</Trans>
      </button>
    </div>
  )
}

function ToCopy({ label, value }: { readonly label: string; readonly value: string }) {
  const [isCopied, setIsCopied] = useState(false)
  return (
    <li>
      <span className="grow">
        {label}
        <br />
        <code>{value}</code>
      </span>
      <button
        type="button"
        className="button"
        aria-label={t`Copy: ${label}`}
        onClick={() => {
          navigator.clipboard.writeText(value).then(
            () => {
              setIsCopied(true)
            },
            () => {
              setIsCopied(false)
            },
          )
        }}
      >
        {isCopied ? t`Copied` : t`Copy`}
      </button>
    </li>
  )
}

function AddApp({ onAdd }: { readonly onAdd: (name: string) => Promise<boolean> }) {
  const [name, setName] = useState('')
  const [isAdding, setIsAdding] = useState(false)

  async function add(event: SubmitEvent) {
    event.preventDefault()
    setIsAdding(true)
    const isAdded = await onAdd(name.trim())
    setIsAdding(false)
    if (isAdded) setName('')
  }

  return (
    <form className="stack" autoComplete="off" onSubmit={(event) => void add(event)}>
      <label className="setting">
        <Trans>Which app</Trans>
        <input
          value={name}
          maxLength={MAX_NAME}
          autoComplete="off"
          placeholder={t`Fastmail`}
          onChange={({ target }) => {
            setName(target.value)
          }}
        />
      </label>
      <p><Trans>Sysler makes a password that works for this app only. You can remove it at any time.</Trans></p>
      <button type="submit" className="button" disabled={isAdding || name.trim() === ''}>
        {isAdding ? t`Making it` : t`Make a password`}
      </button>
    </form>
  )
}
