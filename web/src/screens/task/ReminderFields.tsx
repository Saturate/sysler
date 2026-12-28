import type { Project, Reminder, Task } from '../../api/schema'
import type { Submit } from '../../parts/TaskRow'

const HOUR = 60
const DAY = 24 * HOUR
const BEFORE = [0, 5, 15, 30, HOUR, 2 * HOUR, DAY, 2 * DAY, 7 * DAY]
const AGAIN = [5, 10, 15, 30, HOUR]
const NONE = ''

function counted(count: number, unit: string): string {
  return `${count} ${unit}${count === 1 ? '' : 's'}`
}

export function duration(minutes: number): string {
  if (minutes >= DAY && minutes % DAY === 0) return counted(minutes / DAY, 'day')
  if (minutes >= HOUR && minutes % HOUR === 0) return counted(minutes / HOUR, 'hour')
  return counted(minutes, 'minute')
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
        <legend>Reminder</legend>
        <p>Pick a due date first.</p>
      </fieldset>
    )
  }
  const at = due.time == null ? `at ${project.reminders.whole_day_tasks_at.slice(0, 5)} that day` : 'when it is due'
  const save = (to: Reminder | null) => {
    submit({ type: 'set_reminder', task: task.id, reminder: { seen: reminder, to } })
  }
  return (
    <fieldset disabled={isDisabled}>
      <legend>Reminder</legend>
      <div className="choice">
        <select
          aria-label="When to remind"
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
          <option value={NONE}>No reminder</option>
          {including(BEFORE, reminder?.minutes_before).map((minutes) => (
            <option key={minutes} value={minutes}>
              {minutes === 0 ? `Remind ${at}` : `${duration(minutes)} before`}
            </option>
          ))}
        </select>
        {reminder !== null && (
          <select
            aria-label="Remind again"
            value={reminder.nag_every_minutes ?? NONE}
            onChange={({ target }) => {
              save({ ...reminder, nag_every_minutes: target.value === NONE ? null : Number(target.value) })
            }}
          >
            <option value={NONE}>Remind once</option>
            {including(AGAIN, reminder.nag_every_minutes).map((minutes) => (
              <option key={minutes} value={minutes}>
                Again every {duration(minutes)} until it is done
              </option>
            ))}
          </select>
        )}
      </div>
    </fieldset>
  )
}
