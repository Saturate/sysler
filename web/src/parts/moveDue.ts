import type { Action, Task } from '../api/schema'
import { addDays, daysBetween } from './dates'

export function moveDue(task: Task, to: string, zone: string, shownOn = task.due?.date): Action {
  const { due } = task
  const date = due == null || shownOn === undefined ? to : addDays(due.date, daysBetween(shownOn, to))
  return {
    type: 'set_due',
    task: task.id,
    applies_to: 'this_occurrence',
    due: { seen: due ?? null, to: { date, time: due?.time ?? null, zone: due?.zone ?? zone } },
  }
}
