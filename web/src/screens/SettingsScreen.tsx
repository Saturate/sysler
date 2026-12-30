import { type ReactNode, useState } from 'react'
import type { Household, HouseholdState } from '../device/household'
import type { ReminderChannels } from '../device/reminderChannels'
import type { Theme } from '../api/schema'
import { chooseMode, type Mode, MODES, pickTheme, useLook } from '../look/look'
import { THEMES } from '../look/themes'
import { EditableText } from '../parts/EditableText'
import { CalendarAppSettings } from './CalendarAppSettings'
import { CalendarSettings } from './CalendarSettings'
import { Page } from './Page'
import { ReminderSettings } from './ReminderSettings'
import { addressOf } from './route'

const LONGEST_NAME = 60
const THEME_NAMES: Record<Theme, string> = { freesia: 'Freesia', clementine: 'Clementine' }
const MODE_NAMES: Record<Mode, string> = { device: 'Same as this device', light: 'Light', dark: 'Dark' }

interface Props {
  readonly household: Household
  readonly reminders: ReminderChannels
  readonly state: HouseholdState
  readonly notices: ReactNode
  readonly onSignOut: () => void
}

export function SettingsScreen({ household, reminders, state, notices, onSignOut }: Props) {
  const { theme, mode } = useLook()
  const archived = state.projects.filter((project) => project.archived)
  return (
    <Page name="settings" title="Settings" notices={notices}>
      <h1>Settings</h1>
      {state.me !== undefined && <YourName household={household} name={state.me.label} />}
      <Choices
        name="Theme"
        options={THEMES}
        names={THEME_NAMES}
        chosen={theme}
        onChoose={(chosen) => {
          pickTheme(chosen)
          void household.exchange()
        }}
      />
      <Choices
        name="Light or dark"
        options={MODES}
        names={MODE_NAMES}
        chosen={mode}
        onChoose={chooseMode}
      />
      <p>Your theme is the same on all your devices. Light or dark is for this one.</p>
      <ReminderSettings reminders={reminders} />
      <CalendarSettings links={household.calendars} state={state} />
      <CalendarAppSettings appPasswords={household.appPasswords} />
      <h2 className="apart">Tasks and projects</h2>
      <ul className="links">
        <li>
          <a href={addressOf({ screen: 'trash' })}>Trash</a>
        </li>
        {archived.map(({ id, name }) => (
          <li key={id}>
            <a href={addressOf({ screen: 'project', project: id })}>{name}, archived</a>
          </li>
        ))}
      </ul>
      <h2 className="apart">Account</h2>
      {state.me !== undefined && <p>You are signed in as {state.me.label}.</p>}
      <button type="button" className="button" onClick={onSignOut}>
        Sign out
      </button>
    </Page>
  )
}

function YourName({ household, name }: { readonly household: Household; readonly name: string }) {
  const [isInTrouble, setIsInTrouble] = useState(false)
  return (
    <section className="you" aria-label="Your name">
      <h2 className="apart">Your name</h2>
      <EditableText
        label="Your name"
        value={name}
        maxChars={LONGEST_NAME}
        onSave={({ to }) => {
          household.rename(to).then(
            () => {
              setIsInTrouble(false)
            },
            () => {
              setIsInTrouble(true)
            },
          )
        }}
      />
      <p>This is what people you share a project with see. Click the name to change it.</p>
      {isInTrouble && <p role="alert">Your name was not saved. Check your connection and try again.</p>}
    </section>
  )
}

interface ChoicesProps<Option extends string> {
  readonly name: string
  readonly options: readonly Option[]
  readonly names: Record<Option, string>
  readonly chosen: Option
  readonly onChoose: (option: Option) => void
}

function Choices<Option extends string>({ name, options, names, chosen, onChoose }: ChoicesProps<Option>) {
  return (
    <fieldset className="choices">
      <legend>{name}</legend>
      {options.map((option) => (
        <label key={option}>
          <input
            type="radio"
            name={name}
            checked={option === chosen}
            onChange={() => {
              onChoose(option)
            }}
          />
          {names[option]}
        </label>
      ))}
    </fieldset>
  )
}
