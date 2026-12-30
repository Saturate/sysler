import { t } from '@lingui/core/macro'
import type { Action, Task } from '../api/schema'

const SPECIAL: Partial<Record<Action['type'], (task: string) => string>> = {
  complete_task: (task) => t`Done: ${task}`,
  reopen_task: (task) => t`Not done: ${task}`,
  delete_task: (task) => t`Moved ${task} to the trash`,
  restore_task: (task) => t`Put back ${task}`,
}

export function whatWasDone(actions: readonly Action[], tasks: readonly Task[]): string | undefined {
  const created = actions.find((action) => action.type === 'create_task')
  if (created !== undefined) {
    const { title } = created
    return t`Added “${title}”`
  }
  const action = actions.find((one) => 'task' in one)
  if (action === undefined) return undefined
  const title = tasks.find(({ id }) => id === action.task)?.title
  const task = title === undefined ? t`the task` : t`“${title}”`
  return SPECIAL[action.type]?.(task) ?? t`Changed ${task}`
}
