import type { Task } from '../api/schema'

export const ZONE = 'Europe/Copenhagen'

export function exampleTask(changes: Partial<Task> = {}): Task {
  return {
    id: 'task',
    project: 'project',
    title: 'Bins',
    status: { state: 'open' },
    due: null,
    repeat: null,
    reminder: null,
    reminder_set_by: null,
    priority: 'normal',
    labels: [],
    assignees: [],
    checklist: [],
    notes: { current: { text: '', written_by: [] }, others: [] },
    placement: { column: null, rank: 'a' },
    ...changes,
  }
}
