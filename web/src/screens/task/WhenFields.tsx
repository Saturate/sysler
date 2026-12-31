import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, plural, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { useId, useState } from 'react'
import type { AppliesTo, Task, Unit } from '../../api/schema'
import { capitalised, describeRepeat, weekdayName, WEEKDAYS } from '../../parts/describe'
import { dayChoices } from '../../parts/dayChoices'
import { Options } from '../../parts/Options'
import type { Submit } from '../../parts/TaskRow'
import { choiceFor, type Kind, KINDS, MOST, type RepeatChoice, ruleFor, UNITS } from './repeatChoice'

const KIND_NAMES: Record<Kind, MessageDescriptor> = {
  never: msg`Does not repeat`,
  daily: msg`Every day`,
  weekly: msg`Every week`,
  monthly: msg`Every month, on this date`,
  monthly_last: msg`Every month, on the last day`,
  yearly: msg`Every year, on this date`,
  after_done: msg`Some time after it is done`,
}

function unitName(unit: Unit, count: number): string {
  switch (unit) {
    case 'days':
      return plural(count, { one: 'day', other: 'days' })
    case 'weeks':
      return plural(count, { one: 'week', other: 'weeks' })
    case 'months':
      return plural(count, { one: 'month', other: 'months' })
    case 'years':
      return plural(count, { one: 'year', other: 'years' })
  }
}

const UNIT_OF: Record<Exclude<Kind, 'never' | 'after_done'>, Unit> = {
  daily: 'days',
  weekly: 'weeks',
  monthly: 'months',
  monthly_last: 'months',
  yearly: 'years',
}

interface Props {
  readonly task: Task
  readonly zone: string
  readonly today: string
  readonly isDisabled: boolean
  readonly submit: Submit
  readonly onSaved: () => void
}

export function DueFields({ task, zone, today, isDisabled, submit, onSaved }: Props) {
  const [draft, setDraft] = useState<{ readonly date: string; readonly time: string }>()
  const saved = { date: task.due?.date ?? '', time: task.due?.time?.slice(0, 5) ?? '' }
  const { date, time } = draft ?? saved
  const isChanged = date !== saved.date || time !== saved.time
  const dueZone = task.due?.zone ?? zone
  const canBeCleared = task.due != null && task.repeat == null

  function save(appliesTo: AppliesTo, day = date) {
    const to = day === '' ? null : { date: day, time: time === '' ? null : time, zone: dueZone }
    submit({ type: 'set_due', task: task.id, due: { seen: task.due ?? null, to }, applies_to: appliesTo })
    setDraft(undefined)
    onSaved()
  }

  function pick(day: string) {
    if (day === saved.date) onSaved()
    else if (task.repeat == null) save('this_occurrence', day)
    else setDraft({ date: day, time })
  }

  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Due</Trans></legend>
      <Options label={t`Pick a day`} options={canBeCleared ? [...dayChoices(today), { id: '', name: t`No date` }] : dayChoices(today)} current={date} onPick={pick} />
      <div className="choice">
        <input
          type="date"
          aria-label={t`Due date`}
          value={date}
          onChange={({ target }) => {
            setDraft({ date: target.value, time })
          }}
        />
        <input
          type="time"
          aria-label={t`Due time`}
          value={time}
          disabled={date === ''}
          onChange={({ target }) => {
            setDraft({ date, time: target.value })
          }}
        />
        {dueZone !== zone && time !== '' && <span>{dueZone}</span>}
      </div>
      {isChanged && (
        <div className="choice" role="group" aria-label={t`Save the new date`} data-unsaved>
          {task.repeat == null ? (
            <button
              type="button"
              className="button main"
              onClick={() => {
                save('this_occurrence')
              }}
            >
              <Trans>Save</Trans>
            </button>
          ) : (
            <>
              <button
                type="button"
                className="button"
                onClick={() => {
                  save('this_occurrence')
                }}
              >
                <Trans>Only this one</Trans>
              </button>
              <button
                type="button"
                className="button"
                onClick={() => {
                  save('whole_series')
                }}
              >
                <Trans>This and all later ones</Trans>
              </button>
            </>
          )}
          <button
            type="button"
            className="button"
            onClick={() => {
              setDraft(undefined)
            }}
          >
            <Trans>Cancel</Trans>
          </button>
        </div>
      )}
    </fieldset>
  )
}

export function RepeatFields({ task, isDisabled, submit, onSaved }: Omit<Props, 'zone' | 'today'>) {
  const [draft, setDraft] = useState<RepeatChoice>()
  const everyId = useId()
  const rule = task.repeat?.rule
  if (task.due == null) {
    return (
      <fieldset disabled>
        <legend><Trans>Repeat</Trans></legend>
        <p><Trans>Pick a due date first.</Trans></p>
      </fieldset>
    )
  }
  const { date } = task.due
  const choice = draft ?? choiceFor(rule, date)
  const change = (changes: Partial<RepeatChoice>) => {
    setDraft({ ...choice, ...changes })
  }
  const count = Number.isNaN(choice.every) ? 2 : choice.every
  const isComplete = choice.kind !== 'weekly' || choice.days.length > 0
  const hasNumber = Number.isInteger(choice.every) && choice.every >= 1 && choice.every <= MOST

  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Repeat</Trans></legend>
      {draft === undefined && rule !== undefined && <p>{capitalised(describeRepeat(rule))}.</p>}
      <select
        aria-label={t`How it repeats`}
        value={choice.kind}
        onChange={({ target }) => {
          const kind = KINDS.find((known) => known === target.value)
          if (kind !== undefined) change({ kind })
        }}
      >
        {KINDS.map((kind) => (
          <option key={kind} value={kind}>
            {i18n._(KIND_NAMES[kind])}
          </option>
        ))}
      </select>
      {choice.kind !== 'never' && (
        <div className="choice">
          <label htmlFor={everyId}>{choice.kind === 'after_done' ? t`After` : t`Every`}</label>
          <input
            id={everyId}
            type="number"
            min={1}
            max={MOST}
            value={Number.isNaN(choice.every) ? '' : choice.every}
            onChange={({ target }) => {
              change({ every: target.valueAsNumber })
            }}
          />
          {choice.kind === 'after_done' ? (
            <select
              aria-label={t`Unit`}
              value={choice.unit}
              onChange={({ target }) => {
                const unit = UNITS.find((known) => known === target.value)
                if (unit !== undefined) change({ unit })
              }}
            >
              {UNITS.map((unit) => (
                <option key={unit} value={unit}>
                  {unitName(unit, count)}
                </option>
              ))}
            </select>
          ) : (
            <span>{unitName(UNIT_OF[choice.kind], count)}</span>
          )}
        </div>
      )}
      {choice.kind === 'weekly' && (
        <div className="choice seven">
          {WEEKDAYS.map((day) => (
            <label key={day}>
              <input
                type="checkbox"
                aria-label={capitalised(weekdayName(day))}
                checked={choice.days.includes(day)}
                onChange={({ target }) => {
                  change({
                    days: target.checked ? [...choice.days, day] : choice.days.filter((other) => other !== day),
                  })
                }}
              />
              {weekdayName(day, 'narrow')}
            </label>
          ))}
        </div>
      )}
      {draft !== undefined && (
        <div className="choice" data-unsaved>
          <button
            type="button"
            className="button main"
            disabled={!isComplete || !hasNumber}
            onClick={() => {
              const to = ruleFor(choice, date, rule)
              submit({ type: 'set_repeat', task: task.id, repeat: { seen: rule ?? null, to } })
              setDraft(undefined)
              onSaved()
            }}
          >
            <Trans>Save</Trans>
          </button>
          <button
            type="button"
            className="button"
            onClick={() => {
              setDraft(undefined)
            }}
          >
            <Trans>Cancel</Trans>
          </button>
        </div>
      )}
    </fieldset>
  )
}
