import type { Task } from '../api/schema'
import type { DueNow } from '../rules/rules'

const AFTER_EVERY_DATE = '~'

function placeInList({ due, id }: Task): string {
  return due == null ? `${AFTER_EVERY_DATE} ${id}` : `${due.date} ${due.time ?? ''} ${id}`
}

function inOrder(tasks: readonly Task[]): readonly Task[] {
  const placed = tasks.map((task) => ({ task, place: placeInList(task) }))
  return placed.sort((one, other) => (one.place < other.place ? -1 : 1)).map(({ task }) => task)
}

export function todayLists({ overdue, due, done }: DueNow, day: string) {
  const wasLate = ({ due: was }: Task) => was != null && was.date < day
  return {
    overdue: inOrder([...overdue, ...done.filter(wasLate)]),
    today: inOrder([...due, ...done.filter((task) => !wasLate(task))]),
  }
}
