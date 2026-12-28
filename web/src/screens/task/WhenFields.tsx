import { useId, useState } from 'react'
import type { AppliesTo, Task } from '../../api/schema'
import { capitalised, describeRepeat, WEEKDAYS } from '../../parts/describe'
import type { Submit } from '../../parts/TaskRow'
import { choiceFor, type Kind, KINDS, MOST, type RepeatChoice, ruleFor, UNITS } from './repeatChoice'

const KIND_NAMES: Record<Kind, string> = {
  never: 'Does not repeat',
  daily: 'Every day',
  weekly: 'Every week',
  monthly: 'Every month, on this date',
  monthly_last: 'Every month, on the last day',
  yearly: 'Every year, on this date',
  after_done: 'Some time after it is done',
}

const UNIT_OF: Record<Exclude<Kind, 'never' | 'after_done'>, string> = {
  daily: 'days',
  weekly: 'weeks',
  monthly: 'months',
  monthly_last: 'months',
  yearly: 'years',
}

interface Props {
  readonly task: Task
  readonly zone: string
  readonly isDisabled: boolean
  readonly submit: Submit
}

export function DueFields({ task, zone, isDisabled, submit }: Props) {
  const [draft, setDraft] = useState<{ readonly date: string; readonly time: string }>()
  const saved = { date: task.due?.date ?? '', time: task.due?.time?.slice(0, 5) ?? '' }
  const { date, time } = draft ?? saved
  const isChanged = date !== saved.date || time !== saved.time
  const dueZone = task.due?.zone ?? zone

  function save(appliesTo: AppliesTo) {
    const to = date === '' ? null : { date, time: time === '' ? null : time, zone: dueZone }
    submit({ type: 'set_due', task: task.id, due: { seen: task.due ?? null, to }, applies_to: appliesTo })
    setDraft(undefined)
  }

  return (
    <fieldset disabled={isDisabled}>
      <legend>Due</legend>
      <div className="choice">
        <input
          type="date"
          aria-label="Due date"
          value={date}
          onChange={({ target }) => {
            setDraft({ date: target.value, time })
          }}
        />
        <input
          type="time"
          aria-label="Due time"
          value={time}
          disabled={date === ''}
          onChange={({ target }) => {
            setDraft({ date, time: target.value })
          }}
        />
        {dueZone !== zone && time !== '' && <span>{dueZone}</span>}
      </div>
      {isChanged && (
        <div className="choice" role="group" aria-label="Save the new date">
          {task.repeat == null ? (
            <button
              type="button"
              className="button main"
              onClick={() => {
                save('this_occurrence')
              }}
            >
              Save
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
                Only this one
              </button>
              <button
                type="button"
                className="button"
                onClick={() => {
                  save('whole_series')
                }}
              >
                This and all later ones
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
            Cancel
          </button>
        </div>
      )}
    </fieldset>
  )
}

export function RepeatFields({ task, isDisabled, submit }: Omit<Props, 'zone'>) {
  const [draft, setDraft] = useState<RepeatChoice>()
  const everyId = useId()
  const rule = task.repeat?.rule
  if (task.due == null) {
    return (
      <fieldset disabled>
        <legend>Repeat</legend>
        <p>Pick a due date first.</p>
      </fieldset>
    )
  }
  const { date } = task.due
  const choice = draft ?? choiceFor(rule, date)
  const change = (changes: Partial<RepeatChoice>) => {
    setDraft({ ...choice, ...changes })
  }
  const isComplete = choice.kind !== 'weekly' || choice.days.length > 0
  const hasNumber = Number.isInteger(choice.every) && choice.every >= 1 && choice.every <= MOST

  return (
    <fieldset disabled={isDisabled}>
      <legend>Repeat</legend>
      {draft === undefined && rule !== undefined && <p>{capitalised(describeRepeat(rule))}.</p>}
      <select
        aria-label="How it repeats"
        value={choice.kind}
        onChange={({ target }) => {
          const kind = KINDS.find((known) => known === target.value)
          if (kind !== undefined) change({ kind })
        }}
      >
        {KINDS.map((kind) => (
          <option key={kind} value={kind}>
            {KIND_NAMES[kind]}
          </option>
        ))}
      </select>
      {choice.kind !== 'never' && (
        <div className="choice">
          <label htmlFor={everyId}>{choice.kind === 'after_done' ? 'After' : 'Every'}</label>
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
              aria-label="Unit"
              value={choice.unit}
              onChange={({ target }) => {
                const unit = UNITS.find((known) => known === target.value)
                if (unit !== undefined) change({ unit })
              }}
            >
              {UNITS.map((unit) => (
                <option key={unit}>{unit}</option>
              ))}
            </select>
          ) : (
            <span>{UNIT_OF[choice.kind]}</span>
          )}
        </div>
      )}
      {choice.kind === 'weekly' && (
        <div className="choice">
          {WEEKDAYS.map((day) => (
            <label key={day}>
              <input
                type="checkbox"
                checked={choice.days.includes(day)}
                onChange={({ target }) => {
                  change({
                    days: target.checked ? [...choice.days, day] : choice.days.filter((other) => other !== day),
                  })
                }}
              />
              {capitalised(day)}
            </label>
          ))}
        </div>
      )}
      {draft !== undefined && (
        <div className="choice">
          <button
            type="button"
            className="button main"
            disabled={!isComplete || !hasNumber}
            onClick={() => {
              const to = ruleFor(choice, date, rule)
              submit({ type: 'set_repeat', task: task.id, repeat: { seen: rule ?? null, to } })
              setDraft(undefined)
            }}
          >
            Save
          </button>
          <button
            type="button"
            className="button"
            onClick={() => {
              setDraft(undefined)
            }}
          >
            Cancel
          </button>
        </div>
      )}
    </fieldset>
  )
}
