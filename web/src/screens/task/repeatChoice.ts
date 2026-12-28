import type { RepeatRule, Unit, WeekdayName } from '../../api/schema'
import { WEEKDAYS } from '../../parts/describe'

export const KINDS = ['never', 'daily', 'weekly', 'monthly', 'monthly_last', 'yearly', 'after_done'] as const
export type Kind = (typeof KINDS)[number]
export const UNITS = ['days', 'weeks', 'months', 'years'] as const satisfies readonly Unit[]
export const MOST = 1000

export interface RepeatChoice {
  readonly kind: Kind
  readonly every: number
  readonly days: readonly WeekdayName[]
  readonly unit: Unit
}

const DAY_OF_WEEK_OFFSET = 6

function weekdayOf(date: string): WeekdayName {
  return WEEKDAYS[(new Date(`${date}T00:00:00Z`).getUTCDay() + DAY_OF_WEEK_OFFSET) % 7] ?? 'monday'
}

export function choiceFor(rule: RepeatRule | undefined, due: string): RepeatChoice {
  const usual: RepeatChoice = { kind: 'never', every: 1, days: [weekdayOf(due)], unit: 'days' }
  if (rule === undefined) return usual
  const { every } = rule
  if (rule.from === 'completion') return { ...usual, kind: 'after_done', every, unit: rule.unit }
  switch (rule.cadence.type) {
    case 'daily':
      return { ...usual, kind: 'daily', every }
    case 'weekly':
      return { ...usual, kind: 'weekly', every, days: rule.cadence.days }
    case 'monthly_on':
      return { ...usual, kind: 'monthly', every }
    case 'monthly_on_last_day':
      return { ...usual, kind: 'monthly_last', every }
    case 'yearly_on':
      return { ...usual, kind: 'yearly', every }
  }
}

export function ruleFor(choice: RepeatChoice, due: string, before: RepeatRule | undefined): RepeatRule | null {
  const { kind, every, days, unit } = choice
  const [, month = 1, day = 1] = due.split('-').map(Number)
  const cadence = before?.from === 'due' ? before.cadence : undefined
  switch (kind) {
    case 'never':
      return null
    case 'after_done':
      return { from: 'completion', every, unit }
    case 'daily':
      return { from: 'due', every, cadence: { type: 'daily' } }
    case 'weekly':
      return { from: 'due', every, cadence: { type: 'weekly', days: WEEKDAYS.filter((name) => days.includes(name)) } }
    case 'monthly':
      return { from: 'due', every, cadence: cadence?.type === 'monthly_on' ? cadence : { type: 'monthly_on', day } }
    case 'monthly_last':
      return { from: 'due', every, cadence: { type: 'monthly_on_last_day' } }
    case 'yearly':
      return { from: 'due', every, cadence: cadence?.type === 'yearly_on' ? cadence : { type: 'yearly_on', month, day } }
  }
}
