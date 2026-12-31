import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type ReactNode, useState } from 'react'
import type { Household, HouseholdState } from '../device/household'
import type { ReminderChannels } from '../device/reminderChannels'
import type { Theme } from '../api/schema'
import { LANGUAGE_NAMES, LANGUAGES, pickLanguage, useLanguage } from '../look/language'
import { chooseMode, choosePictures, type Mode, MODES, PICTURES, type Pictures, pickTheme, useLook } from '../look/look'
import { THEMES } from '../look/themes'
import { EditableText } from '../parts/EditableText'
import { CalendarAppSettings } from './CalendarAppSettings'
import { CalendarSettings } from './CalendarSettings'
import { Page } from './Page'
import { ReminderSettings } from './ReminderSettings'
import { addressOf } from './route'

const LONGEST_NAME = 60
const THEME_NAMES: Record<Theme, string> = { freesia: 'Freesia', clementine: 'Clementine' }
const PICTURE_NAMES: Record<Pictures, MessageDescriptor> = { icons: msg`Draw them as icons`, emojis: msg`Leave them as they are` }
const MODE_NAMES: Record<Mode, MessageDescriptor> = { device: msg`Same as this device`, light: msg`Light`, dark: msg`Dark` }

interface Props {
  readonly household: Household
  readonly reminders: ReminderChannels
  readonly state: HouseholdState
  readonly notices: ReactNode
  readonly onSignOut: () => void
}

export function SettingsScreen({ household, reminders, state, notices, onSignOut }: Props) {
  const { theme, mode, pictures } = useLook()
  const language = useLanguage()
  const archived = state.projects.filter((project) => project.archived)
  return (
    <Page name="settings" title={t`Settings`} notices={notices}>
      <h1><Trans>Settings</Trans></h1>
      {state.me !== undefined && <YourName household={household} name={state.me.label} />}
      <Choices
        name={t`Language`}
        options={LANGUAGES}
        nameOf={(option) => LANGUAGE_NAMES[option]}
        chosen={language}
        onChoose={(picked) => {
          pickLanguage(picked)
          void household.exchange()
        }}
      />
      <p><Trans>Your reminders are in this language too.</Trans></p>
      <Choices
        name={t`Theme`}
        options={THEMES}
        nameOf={(option) => THEME_NAMES[option]}
        chosen={theme}
        onChoose={(chosen) => {
          pickTheme(chosen)
          void household.exchange()
        }}
      />
      <Choices
        name={t`Light or dark`}
        options={MODES}
        nameOf={(option) => i18n._(MODE_NAMES[option])}
        chosen={mode}
        onChoose={chooseMode}
      />
      <Choices
        name={t`Emojis in your text`}
        options={PICTURES}
        nameOf={(option) => i18n._(PICTURE_NAMES[option])}
        chosen={pictures}
        onChoose={choosePictures}
      />
      <p><Trans>Your theme is the same on all your devices. Light or dark, and how emojis look, is for this one.</Trans></p>
      <ReminderSettings reminders={reminders} />
      <CalendarSettings links={household.calendars} state={state} />
      <CalendarAppSettings appPasswords={household.appPasswords} projects={state.projects} />
      <h2 className="apart"><Trans>Tasks and projects</Trans></h2>
      <ul className="links">
        <li>
          <a href={addressOf({ screen: 'trash' })}><Trans>Trash</Trans></a>
        </li>
        {archived.map(({ id, name }) => (
          <li key={id}>
            <a href={addressOf({ screen: 'project', project: id })}><Trans>{name}, archived</Trans></a>
          </li>
        ))}
      </ul>
      <h2 className="apart"><Trans>Account</Trans></h2>
      {state.me !== undefined && <p><SignedInAs name={state.me.label} /></p>}
      <button type="button" className="button" onClick={onSignOut}>
        <Trans>Sign out</Trans>
      </button>
    </Page>
  )
}

function YourName({ household, name }: { readonly household: Household; readonly name: string }) {
  const [isInTrouble, setIsInTrouble] = useState(false)
  return (
    <section className="you" aria-label={t`Your name`}>
      <h2 className="apart"><Trans>Your name</Trans></h2>
      <EditableText
        label={t`Your name`}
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
      <p><Trans>This is what people you share a project with see. Click the name to change it.</Trans></p>
      {isInTrouble && <p role="alert"><Trans>Your name was not saved. Check your connection and try again.</Trans></p>}
    </section>
  )
}

function SignedInAs({ name }: { readonly name: string }) {
  return <Trans>You are signed in as {name}.</Trans>
}

interface ChoicesProps<Option extends string> {
  readonly name: string
  readonly options: readonly Option[]
  readonly nameOf: (option: Option) => string
  readonly chosen: Option
  readonly onChoose: (option: Option) => void
}

function Choices<Option extends string>({ name, options, nameOf, chosen, onChoose }: ChoicesProps<Option>) {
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
          {nameOf(option)}
        </label>
      ))}
    </fieldset>
  )
}
