import type { Action, Task } from '../api/schema'

const SPECIAL: Partial<Record<Action['type'], (title: string) => string>> = {
  complete_task: (title) => `Done: ${title}`,
  reopen_task: (title) => `Not done: ${title}`,
  delete_task: (title) => `Moved ${title} to the trash`,
  restore_task: (title) => `Put back ${title}`,
}

export function whatWasDone(actions: readonly Action[], tasks: readonly Task[]): string | undefined {
  const created = actions.find((action) => action.type === 'create_task')
  if (created !== undefined) return `Added “${created.title}”`
  const action = actions.find((one) => 'task' in one)
  if (action === undefined) return undefined
  const title = tasks.find(({ id }) => id === action.task)?.title
  const named = title === undefined ? 'the task' : `“${title}”`
  return SPECIAL[action.type]?.(named) ?? `Changed ${named}`
}
