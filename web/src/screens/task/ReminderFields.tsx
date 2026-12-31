import { plural, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { Project, Reminder, Task } from '../../api/schema'
import type { Submit } from '../../parts/TaskRow'

const HOUR = 60
const DAY = 24 * HOUR
const BEFORE = [0, 5, 15, 30, HOUR, 2 * HOUR, DAY, 2 * DAY, 7 * DAY]
const AGAIN = [5, 10, 15, 30, HOUR]
const NONE = ''

type Length = readonly [count: number, unit: 'day' | 'hour' | 'minute']

function lengthOf(minutes: number): Length {
  if (minutes >= DAY && minutes % DAY === 0) return [minutes / DAY, 'day']
  return minutes >= HOUR && minutes % HOUR === 0 ? [minutes / HOUR, 'hour'] : [minutes, 'minute']
}

export function before(minutes: number): string {
  const [count, unit] = lengthOf(minutes)
  switch (unit) {
    case 'day':
      return plural(count, { one: '# day before', other: '# days before' })
    case 'hour':
      return plural(count, { one: '# hour before', other: '# hours before' })
    case 'minute':
      return plural(count, { one: '# minute before', other: '# minutes before' })
  }
}

export function untilItIsDone(minutes: number): string {
  const [count, unit] = lengthOf(minutes)
  switch (unit) {
    case 'day':
      return plural(count, { one: 'Again every # day until it is done', other: 'Again every # days until it is done' })
    case 'hour':
      return plural(count, { one: 'Again every # hour until it is done', other: 'Again every # hours until it is done' })
    case 'minute':
      return plural(count, {
        one: 'Again every # minute until it is done',
        other: 'Again every # minutes until it is done',
      })
  }
}

function including(options: readonly number[], current: number | null | undefined): readonly number[] {
  return current == null || options.includes(current) ? options : [...options, current].sort((a, b) => a - b)
}

interface Props {
  readonly task: Task
  readonly project: Project
  readonly isDisabled: boolean
  readonly submit: Submit
}

export function ReminderFields({ task, project, isDisabled, submit }: Props) {
  const { reminder, due } = task
  if (due == null) {
    return (
      <fieldset disabled>
        <legend><Trans>Reminder</Trans></legend>
        <p><Trans>Pick a due date first.</Trans></p>
      </fieldset>
    )
  }
  const time = project.reminders.whole_day_tasks_at.slice(0, 5)
  const onTime = due.time == null ? t`Remind at ${time} that day` : t`Remind when it is due`
  const save = (to: Reminder | null) => {
    submit({ type: 'set_reminder', task: task.id, reminder: { seen: reminder, to } })
  }
  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Reminder</Trans></legend>
      <div className="choice">
        <select
          aria-label={t`When to remind`}
          value={reminder?.minutes_before ?? NONE}
          onChange={({ target }) => {
            const minutes = Number(target.value)
            save(
              target.value === NONE
                ? null
                : { minutes_before: minutes, nag_every_minutes: reminder?.nag_every_minutes ?? null },
            )
          }}
        >
          <option value={NONE}><Trans>No reminder</Trans></option>
          {including(BEFORE, reminder?.minutes_before).map((minutes) => (
            <option key={minutes} value={minutes}>
              {minutes === 0 ? onTime : before(minutes)}
            </option>
          ))}
        </select>
        {reminder !== null && (
          <select
            aria-label={t`Remind again`}
            value={reminder.nag_every_minutes ?? NONE}
            onChange={({ target }) => {
              save({ ...reminder, nag_every_minutes: target.value === NONE ? null : Number(target.value) })
            }}
          >
            <option value={NONE}><Trans>Remind once</Trans></option>
            {including(AGAIN, reminder.nag_every_minutes).map((minutes) => (
              <option key={minutes} value={minutes}>
                {untilItIsDone(minutes)}
              </option>
            ))}
          </select>
        )}
      </div>
    </fieldset>
  )
}
