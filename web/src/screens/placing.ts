import { t } from '@lingui/core/macro'
import type { Action, Project, Task } from '../api/schema'
import { rankBetween } from '../rules/rules'

type Card = Pick<Task, 'id' | 'placement'>

export interface Lane {
  readonly column: string | null
  readonly name: string
  readonly open: readonly Task[]
  readonly done: readonly Task[]
}

function byKey<Item>(items: readonly Item[], keyOf: (item: Item) => string): readonly Item[] {
  const keyed = items.map((item) => ({ item, key: keyOf(item) }))
  return keyed.sort((one, other) => (one.key < other.key ? -1 : 1)).map(({ item }) => item)
}

const inPlace = (tasks: readonly Task[]) => byKey(tasks, ({ placement, id }) => `${placement.rank} ${id}`)

function doneAt({ status }: Task): string {
  return status.state === 'done' ? status.at : ''
}

export function inRankOrder(columns: Project['board']['columns']) {
  return byKey(Object.entries(columns), ([id, { rank }]) => `${rank} ${id}`)
}

export function lanesOf(project: Project, tasks: readonly Task[]): readonly Lane[] {
  const { columns } = project.board
  const here = tasks.filter((task) => task.project === project.id)
  const columnOf = ({ placement: { column } }: Task) => (column != null && column in columns ? column : null)
  const lane = (column: string | null, name: string): Lane => {
    const inLane = here.filter((task) => columnOf(task) === column)
    return {
      column,
      name,
      open: inPlace(inLane.filter(({ status }) => status.state === 'open')),
      done: byKey(
        inLane.filter(({ status }) => status.state === 'done'),
        doneAt,
      ).toReversed(),
    }
  }
  const named = inRankOrder(columns)
  const elsewhere = lane(null, named.length === 0 ? t`Tasks` : t`Not in a column`)
  const isNeeded = named.length === 0 || elsewhere.open.length + elsewhere.done.length > 0
  return [...(isNeeded ? [elsewhere] : []), ...named.map(([id, { name }]) => lane(id, name))]
}

export function spotIn(
  open: readonly Card[],
  moving: readonly Card[],
  target: string | undefined,
): { readonly others: readonly Card[]; readonly position: number } {
  const ids = new Set(moving.map(({ id }) => id))
  const others = open.filter(({ id }) => !ids.has(id))
  const found = others.findIndex(({ id }) => id === target)
  if (found === -1) return { others, position: others.length }
  const start = open.findIndex(({ id }) => ids.has(id))
  const comesFromAbove = start !== -1 && start < open.findIndex(({ id }) => id === target)
  return { others, position: comesFromAbove ? found + 1 : found }
}

export function ranksBetween(count: number, left?: string, right?: string): readonly string[] | undefined {
  const ranks: string[] = []
  let last = left
  while (ranks.length < count) {
    const next = rankBetween(last, right)
    if (next === undefined) return undefined
    ranks.push(next)
    last = next
  }
  return ranks
}

export function placeCards(
  moving: readonly Card[],
  column: string | null,
  others: readonly Card[],
  position: number,
  movedAt: string,
): readonly Action[] | undefined {
  const left = others[position - 1]?.placement.rank
  const following = others.slice(position)
  for (let pushed = 0; pushed <= following.length; pushed += 1) {
    const cards = [...moving, ...following.slice(0, pushed)]
    const ranks = ranksBetween(cards.length, left, following[pushed]?.placement.rank)
    if (ranks === undefined) continue
    return cards.map((task, index) => ({
      type: 'move_card',
      task: task.id,
      placement: { seen: task.placement, to: { column, rank: ranks[index] ?? '' } },
      moved_at: movedAt,
    }))
  }
  return undefined
}

export function itemItFollows(ids: readonly string[], moved: string, target: string): string | null {
  const others = ids.filter((id) => id !== moved)
  return others[ids.indexOf(target) - 1] ?? null
}

export function moveColumn(project: Project, from: number, to: number): readonly Action[] {
  const ordered = inRankOrder(project.board.columns)
  const moved = ordered[from]
  const ranks = ranksBetween(ordered.length)
  if (moved === undefined || ranks === undefined || from === to) return []
  const after = ordered.toSpliced(from, 1).toSpliced(to, 0, moved)
  return after.flatMap(([column, { rank }], index) => {
    const next = ranks[index] ?? rank
    return next === rank
      ? []
      : [{ type: 'move_column', project: project.id, column, rank: { seen: rank, to: next } } as const]
  })
}
