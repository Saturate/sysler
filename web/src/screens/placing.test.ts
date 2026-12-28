import { beforeAll, expect, it } from 'vitest'
import type { Project, Task } from '../api/schema'
import { exampleTask } from '../parts/exampleTask'
import { loadRulesFromDisk } from '../rules/story'
import { inRankOrder, itemItFollows, lanesOf, moveColumn, placeCards, spotIn } from './placing'

const NOW = '2027-01-05T10:00:00Z'

beforeAll(loadRulesFromDisk)

function card(id: string, rank = '', column: string | null = 'todo'): Task {
  return exampleTask({ id, placement: { column, rank } })
}

function board(columns: Project['board']['columns']): Project {
  return {
    id: 'project',
    name: 'Home',
    archived: false,
    members: {},
    reminders: { when_unassigned: 'everyone', whole_day_tasks_at: '09:00:00' },
    board: { columns, labels: {}, done_column: null },
  }
}

const COLUMNS = { todo: { name: 'To do', rank: 'a' }, doing: { name: 'Doing', rank: 'b' } }

function orderAfter(cards: readonly Task[], moving: readonly string[], position: number) {
  const others = cards.filter(({ id }) => !moving.includes(id))
  const taken = cards.filter(({ id }) => moving.includes(id))
  const actions = placeCards(taken, 'todo', others, position, NOW)
  if (actions === undefined) throw new Error('there is always room here')
  const moved = new Map(actions.map((action) => (action.type === 'move_card' ? [action.task, action.placement.to] : ['', null])))
  const after = cards.map((task) => ({ ...task, placement: moved.get(task.id) ?? task.placement }))
  const [lane] = lanesOf(board(COLUMNS), after)
  return { order: lane?.open.map(({ id }) => id).join(''), changes: actions.length }
}

const FRESH = ['a', 'b', 'c', 'd'].map((id) => card(id))

it.each([
  [0, 'dabc'],
  [1, 'adbc'],
  [2, 'abdc'],
  [3, 'abcd'],
])('puts a card at place %i, also among cards that were never placed', (position, order) => {
  expect(orderAfter(FRESH, ['d'], position).order).toBe(order)
})

it('moves only the card itself when its neighbours have a place already', () => {
  const placed = [card('a', 'c'), card('b', 'g'), card('c', 'm'), card('d', 't')]
  expect(orderAfter(placed, ['d'], 1)).toEqual({ order: 'adbc', changes: 1 })
})

it('keeps the order of several cards that are moved together', () => {
  const placed = [card('a', 'c'), card('b', 'g'), card('c', 'm'), card('d', 't')]
  expect(orderAfter(placed, ['c', 'd'], 0)).toEqual({ order: 'cdab', changes: 2 })
})

it('still has room after a card was put first a hundred times', () => {
  let cards: readonly Task[] = [card('a', 'c'), card('b', 'g')]
  for (let turn = 0; turn < 100; turn += 1) {
    const last = cards.at(-1)
    if (last === undefined) throw new Error('the cards do not disappear')
    const [action] = placeCards([last], 'todo', cards.slice(0, -1), 0, NOW) ?? []
    if (action?.type !== 'move_card') throw new Error('there is always room here')
    cards = [{ ...last, placement: action.placement.to }, ...cards.slice(0, -1)]
  }
  expect(cards.map(({ id }) => id).join('')).toBe('ab')
})

it('shows a task whose column is gone, instead of losing it', () => {
  const tasks = [card('a'), card('b', '', 'removed'), card('c', '', null)]
  const lanes = lanesOf(board(COLUMNS), tasks)
  expect(lanes.map(({ name, open }) => [name, open.map(({ id }) => id).join('')])).toEqual([
    ['Not in a column', 'bc'],
    ['To do', 'a'],
    ['Doing', ''],
  ])
  expect(lanesOf(board({}), tasks).map(({ name, open }) => [name, open.length])).toEqual([['Tasks', 3]])
})

it('puts what was finished last at the top of what is done', () => {
  const done = (id: string, at: string) => ({ ...card(id), status: { state: 'done', at, by: 'me' } as const })
  const [lane] = lanesOf(board(COLUMNS), [done('a', '2027-01-01T10:00:00Z'), done('b', '2027-01-02T10:00:00Z')])
  expect(lane?.done.map(({ id }) => id)).toEqual(['b', 'a'])
})

it.each([
  ['a', 'b', 'bacd'],
  ['a', 'd', 'bcda'],
  ['d', 'b', 'adbc'],
  ['new', 'b', 'anewbcd'],
  ['a', undefined, 'bcda'],
])('drops %s on %s where the line shows it: after a card below it, before any other', (moved, target, order) => {
  const { others, position } = spotIn(FRESH, [card(moved)], target)
  expect(others.map(({ id }) => id).toSpliced(position, 0, moved).join('')).toBe(order)
})

it.each([
  [0, 2, 'bca'],
  [2, 0, 'cab'],
  [1, 2, 'acb'],
  [1, 1, 'abc'],
])('moves the column at %i to %i', (from, to, order) => {
  const columns = { a: { name: 'A', rank: 'b' }, b: { name: 'B', rank: 'c' }, c: { name: 'C', rank: 'd' } }
  const moved = moveColumn(board(columns), from, to).flatMap((action) =>
    action.type === 'move_column' ? [[action.column, { name: '', rank: action.rank.to }] as const] : [],
  )
  expect(inRankOrder({ ...columns, ...Object.fromEntries(moved) }).map(([id]) => id).join('')).toBe(order)
})

it.each([
  ['a', 'c', 'c'],
  ['c', 'a', null],
  ['c', 'b', 'a'],
  ['a', 'b', 'b'],
])('drops the checklist item %s on %s, right after %s', (moved, target, after) => {
  expect(itemItFollows(['a', 'b', 'c'], moved, target)).toBe(after)
})
