import { expect, it } from 'vitest'
import type { Task } from '../api/schema'
import { exampleTask, ZONE } from '../parts/exampleTask'
import { todayLists } from './todayLists'

const DAY = '2027-01-05'
function task(id: string, date?: string, time?: string): Task {
  return exampleTask({ id, due: date === undefined ? null : { date, time: time ?? null, zone: ZONE } })
}

it('leaves a finished task where it was, so ticking one does not move the rest', () => {
  const [early, middle, late] = [task('a', DAY, '08:00:00'), task('b', DAY, '09:00:00'), task('c', DAY, '10:00:00')]
  const before = todayLists({ overdue: [], due: [early, middle, late], done: [] }, DAY)
  const after = todayLists({ overdue: [], due: [early, late], done: [middle] }, DAY)
  expect(after.today.map(({ id }) => id)).toEqual(before.today.map(({ id }) => id))
})

it('keeps a late task among the late ones, and one without a date last', () => {
  const lists = todayLists({ overdue: [], due: [task('b', DAY)], done: [task('a', '2027-01-02'), task('0')] }, DAY)
  expect(lists.overdue.map(({ id }) => id)).toEqual(['a'])
  expect(lists.today.map(({ id }) => id)).toEqual(['b', '0'])
})
